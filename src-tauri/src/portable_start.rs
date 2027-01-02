//! The portable program's first start ([`lizzie_core::storage::portable`]): before the program
//! itself starts, a small window (ui/portable.html) asks whether to copy the data of the program
//! installed on this computer into the portable folder, shows the copy's progress and lets it be
//! cancelled. The program starts once the question is answered. Closing the window unanswered (its
//! close box, or Esc at the question) quits, and the next start asks again; closing it during the
//! copy stops the copy first.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lizzie_core::settings::Language;
use lizzie_core::storage::portable::{CopyOutcome, ExistingData, NotCopied};
use lizzie_core::storage::StorageRoots;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

use crate::storage::WebviewData;

pub const LABEL: &str = "portable-start";

/// The program's start, run once the question is answered, with what the copy did not bring.
pub type Start = Box<dyn FnOnce(&AppHandle, Vec<NotCopied>) -> Result<(), Box<dyn std::error::Error>> + Send>;

struct FirstStart {
    existing: Mutex<ExistingData>,
    language: Language,
    start: Mutex<Option<Start>>,
    copying: AtomicBool,
    cancel: Arc<AtomicBool>,
    /// The window was closed during the copy: the program quits once the copy has stopped.
    quit: AtomicBool,
}

/// What the window shows.
#[derive(Serialize)]
pub struct FirstStartView {
    language: Language,
    /// The space the copy needs.
    bytes: u64,
    /// Where its engines-and-games folder should be while that cannot be read.
    folder_unavailable: Option<String>,
    /// A move of that folder is not finished.
    folder_moving: bool,
}

/// The copy's progress and end, as the window hears it; a finished copy closes the window.
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum CopyEvent {
    Progress { copied: u64, total: u64 },
    Cancelled,
    /// `left`: part of the copy could not be removed (the next start or choice removes it).
    /// `move_unfinished`: the installed program's 0.1.0 data migration is not finished.
    /// `folder_unavailable`: its engines-and-games folder cannot be read.
    /// `folder_moving`: a move of that folder is not finished.
    Failed { detail: String, left: bool, move_unfinished: bool, folder_unavailable: bool, folder_moving: bool },
}

/// Asks the question in its window; `start` starts the program afterwards.
pub fn open(app: &AppHandle, existing: ExistingData, start: Start) -> tauri::Result<()> {
    app.manage(FirstStart {
        existing: Mutex::new(existing),
        language: Language::from_system_locale(sys_locale::get_locale().as_deref()),
        start: Mutex::new(Some(start)),
        copying: AtomicBool::new(false),
        cancel: Arc::new(AtomicBool::new(false)),
        quit: AtomicBool::new(false),
    });
    let bar_height = if cfg!(target_os = "macos") { 30.0 } else { 32.0 };
    let builder = crate::window_frame::builder(app, LABEL, "portable.html")?
        .title("LizzieYzy Next")
        .inner_size(560.0, 360.0 + bar_height)
        .center()
        .webview_data(app);
    crate::window_frame::open(builder)?;
    Ok(())
}

/// The window's close box: during the copy it stops the copy (which removes what it copied) and
/// keeps the window until then; true when the window stays.
pub fn closing(app: &AppHandle) -> bool {
    let first = app.state::<FirstStart>();
    if !first.copying.load(Ordering::SeqCst) {
        return false;
    }
    first.quit.store(true, Ordering::SeqCst);
    first.cancel.store(true, Ordering::SeqCst);
    true
}

/// Starts the program and closes the window.
fn proceed(app: &AppHandle, not_copied: Vec<NotCopied>) {
    let Some(start) = app.state::<FirstStart>().start.lock().unwrap().take() else {
        return;
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(e) = start(&handle, not_copied) {
            let logs = handle.state::<StorageRoots>().storage().logs_dir;
            crate::startup::report(Some(&logs), &crate::startup::Failure::Other(e.to_string()));
            std::process::exit(1);
        }
        if let Some(window) = handle.get_webview_window(LABEL) {
            let _ = window.destroy();
        }
    });
}

#[tauri::command]
pub fn portable_start_view(app: AppHandle) -> FirstStartView {
    let first = app.state::<FirstStart>();
    let existing = first.existing.lock().unwrap();
    FirstStartView {
        language: first.language,
        bytes: existing.bytes(),
        folder_unavailable: existing.folder_unavailable().map(str::to_owned),
        folder_moving: existing.folder_moving(),
    }
}

/// 复制数据: copies off the interface thread and reports to `events`.
#[tauri::command]
pub fn portable_start_copy(app: AppHandle, events: Channel<CopyEvent>) {
    let first = app.state::<FirstStart>();
    if first.copying.swap(true, Ordering::SeqCst) {
        return;
    }
    first.cancel.store(false, Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        let first = app.state::<FirstStart>();
        let existing = {
            let mut existing = first.existing.lock().unwrap();
            // The installed program may have gone on meanwhile, and a disk may be connected by now:
            // the copy takes what is there now, and so does the space shown for it.
            if let Ok(Some(found)) = existing.look_again() {
                *existing = found;
            }
            existing.clone()
        };
        let total = existing.bytes();
        let _ = events.send(CopyEvent::Progress { copied: 0, total });
        let cancel = first.cancel.clone();
        let mut sent = Instant::now();
        let result = existing.copy(&mut |copied| {
            if sent.elapsed() >= Duration::from_millis(100) {
                sent = Instant::now();
                let _ = events.send(CopyEvent::Progress { copied, total });
            }
            !cancel.load(Ordering::SeqCst)
        });
        first.copying.store(false, Ordering::SeqCst);
        if first.quit.load(Ordering::SeqCst) {
            app.exit(0);
            return;
        }
        let _ = match result {
            Ok(CopyOutcome::Copied(not_copied)) => {
                let _ = events.send(CopyEvent::Progress { copied: total, total });
                proceed(&app, not_copied);
                Ok(())
            }
            Ok(CopyOutcome::Cancelled) => events.send(CopyEvent::Cancelled),
            Err(failure) => events.send(CopyEvent::Failed {
                detail: failure.error.to_string(),
                left: failure.left,
                move_unfinished: failure.move_unfinished,
                folder_unavailable: failure.folder_unavailable,
                folder_moving: failure.folder_moving,
            }),
        };
    });
}

/// 取消 during the copy.
#[tauri::command]
pub fn portable_start_cancel(app: AppHandle) {
    app.state::<FirstStart>().cancel.store(true, Ordering::SeqCst);
}

/// Esc at the question: closes the window as its close box does.
#[tauri::command]
pub fn portable_start_close(window: tauri::WebviewWindow) -> Result<(), String> {
    window.close().map_err(|e| e.to_string())
}

/// 从空白开始: records the answer and starts the program. Async, so off the interface thread: on
/// Windows a web view made inside the page's call would wait for that call to return, for ever.
#[tauri::command]
pub async fn portable_start_empty(app: AppHandle) -> Result<(), String> {
    app.state::<FirstStart>().existing.lock().unwrap().start_empty().map_err(|e| e.to_string())?;
    proceed(&app, Vec::new());
    Ok(())
}
