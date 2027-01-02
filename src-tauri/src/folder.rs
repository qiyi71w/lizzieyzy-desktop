//! 存放位置 ([`lizzie_core::workbench`]'s folder flow): the folder chooser, the file work of planning
//! and changing the 引擎与棋谱文件夹's location off the workbench lock, and the notice of a process
//! that starts while another one changes it.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use lizzie_core::api::{ApiError, CommandResult, ErrorKind, FolderCommand, FolderRefusal, FolderResult};
use lizzie_core::settings::Language;
use lizzie_core::storage::location::{self, Location};
use lizzie_core::storage::migration::SystemFiles;
use lizzie_core::storage::moving::{self, Resumed};
use lizzie_core::storage::process_lock::ProcessLock;
use lizzie_core::storage::StorageRoots;
use lizzie_core::workbench::{folder_changing_text, FolderExit, FolderStep};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;

use crate::{publish, State};

fn answer(result: FolderResult) -> CommandResult {
    CommandResult::Folder { result: Box::new(result) }
}

fn refused(refusal: FolderRefusal) -> CommandResult {
    answer(FolderResult::Refused { refusal })
}

async fn off_lock<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))
}

pub async fn dispatch(app: AppHandle, shared: State, op: FolderCommand) -> Result<CommandResult, ApiError> {
    match op {
        FolderCommand::Measure => {
            measure(&app, &shared);
            Ok(CommandResult::Done)
        }
        FolderCommand::Pick { title } => {
            // Beside the folder in use, when its place can be reached.
            let near = shared.workbench.lock().unwrap().storage().resources_dir.parent().map(PathBuf::from);
            let dialog = app.dialog().clone();
            let picked = off_lock(move || {
                let mut builder = dialog.file().set_title(title);
                if let Some(dir) = near.filter(|dir| dir.is_dir()) {
                    builder = builder.set_directory(dir);
                }
                builder.blocking_pick_folder()
            })
            .await?;
            Ok(match picked.and_then(|p| p.into_path().ok()) {
                Some(path) => CommandResult::FolderChosen { path: path.to_string_lossy().into_owned() },
                None => CommandResult::Unchanged,
            })
        }
        FolderCommand::Plan { choice } => {
            let planning = match shared.workbench.lock().unwrap().begin_folder_plan(choice) {
                Ok(planning) => planning,
                Err(refusal) => return Ok(refused(refusal)),
            };
            let planned = off_lock(move || planning.run()).await?;
            let plan = shared.workbench.lock().unwrap().complete_folder_plan(planned);
            publish(&app, &shared);
            Ok(plan.map_or_else(refused, |plan| answer(FolderResult::Plan { plan })))
        }
        FolderCommand::Switch { plan } => {
            let begun = shared.workbench.lock().unwrap().begin_folder_switch(plan);
            publish(&app, &shared);
            Ok(match begun {
                Ok(id) => {
                    std::thread::spawn(move || switch(&app, &shared, id));
                    answer(FolderResult::Started)
                }
                Err(refusal) => refused(refusal),
            })
        }
        FolderCommand::Cancel => {
            let stopped = shared.workbench.lock().unwrap().cancel_folder_switch();
            publish(&app, &shared);
            Ok(if stopped { CommandResult::Done } else { CommandResult::Unchanged })
        }
        FolderCommand::Retry => {
            let Some(retry) = shared.workbench.lock().unwrap().begin_folder_retry() else {
                return Ok(CommandResult::Unchanged);
            };
            let retried = off_lock(move || retry.run()).await?;
            let back = {
                let mut wb = shared.workbench.lock().unwrap();
                wb.complete_folder_retry(retried) && wb.folder_guard().is_usable()
            };
            publish(&app, &shared);
            if back {
                crate::check_launches(&app, &shared);
                crate::resources::startup(app.clone(), shared.clone());
                measure(&app, &shared);
            }
            Ok(if back { CommandResult::Done } else { CommandResult::Unchanged })
        }
        FolderCommand::OpenLeft { path } => {
            let Some(folder) = shared.workbench.lock().unwrap().left_folder(&path) else {
                return Ok(CommandResult::Unchanged);
            };
            app.opener()
                .open_path(folder.to_string_lossy(), None::<&str>)
                .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
            Ok(CommandResult::Done)
        }
    }
}

/// Measures the folder in the background; the view shows what it found.
fn measure(app: &AppHandle, shared: &State) {
    let Some(job) = shared.workbench.lock().unwrap().begin_folder_measure() else { return };
    let (app, shared) = (app.clone(), shared.clone());
    std::thread::spawn(move || {
        let measured = job.run();
        if shared.workbench.lock().unwrap().complete_folder_measure(measured) {
            publish(&app, &shared);
        }
    });
}

/// Carries the change `id` through its steps.
fn switch(app: &AppHandle, shared: &State, id: u64) {
    let job = loop {
        let step = shared.workbench.lock().unwrap().folder_step(id);
        match step {
            FolderStep::Wait => std::thread::sleep(Duration::from_millis(50)),
            FolderStep::Run(job) => break Some(job),
            FolderStep::Ended => break None,
        }
    };
    publish(app, shared);
    if let Some(job) = job {
        let mut shown: Option<Instant> = None;
        let mut progress = |done, total| {
            if shown.is_none_or(|at| at.elapsed() >= Duration::from_millis(120)) {
                shown = Some(Instant::now());
                if shared.workbench.lock().unwrap().folder_progress(id, done, total) {
                    publish(app, shared);
                }
            }
        };
        let ready = job.run(&SystemFiles, &mut progress);
        let (cleanup, usable) = {
            let mut wb = shared.workbench.lock().unwrap();
            (wb.complete_folder_switch(id, ready, &SystemFiles), wb.folder_guard().is_usable())
        };
        crate::check_launches(app, shared);
        publish(app, shared);
        // What this computer and the folder in use have: at once when it is in use already, as
        // what is left to remove may take long.
        if usable {
            crate::resources::startup(app.clone(), shared.clone());
        }
        if let Some(cleanup) = cleanup {
            let cleaned = cleanup.run(&SystemFiles, &mut progress);
            shared.workbench.lock().unwrap().complete_folder_cleanup(cleaned);
            crate::check_launches(app, shared);
            publish(app, shared);
        }
        if !usable {
            crate::resources::startup(app.clone(), shared.clone());
        }
    }
    measure(app, shared);
    // The window was closed meanwhile and waits for the change to end.
    if shared.close_after_folder.swap(false, Ordering::SeqCst) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.close();
        }
    }
}

/// The move the program ended in before is finished or taken back, when this process is the only
/// one; before anything reads the settings. With `found`, the location then.
pub fn resume(roots: &StorageRoots, found: Location, lock: &mut ProcessLock) -> (Location, Option<Resumed>) {
    let begun = found.moving.is_some() || roots.local_data.join(moving::LIST).exists();
    if !begun || lock.alone().is_err() {
        return (found, None);
    }
    let resumed = moving::resume(&roots.local_data, &found, Some(&roots.storage().config_file), &SystemFiles);
    lock.share();
    (location::locate(roots), resumed)
}

/// The user's answer to the question of closing the program during a move.
#[tauri::command]
pub fn resolve_exit_folder(app: AppHandle, state: tauri::State<'_, State>, leave: bool) {
    if !leave {
        crate::output::cancel_exit(&state);
        return;
    }
    // Held until the end of the change is told to close the window.
    let mut wb = state.workbench.lock().unwrap();
    let wait = wb.folder_exit(true) == FolderExit::Wait;
    state.close_after_folder.store(wait, Ordering::SeqCst);
    drop(wb);
    publish(&app, &state);
    if !wait {
        crate::output::close_main(&app);
    }
}

/// Another process is changing the folder's location: says so and ends the program.
pub fn end_during_switch(app: &AppHandle) {
    let (text, close) = folder_changing_text(Language::from_system_locale(sys_locale::get_locale().as_deref()));
    let ended = app.clone();
    app.dialog()
        .message(text)
        .title("LizzieYzy Next")
        .kind(MessageDialogKind::Info)
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCustom(close))
        .show(move |_| ended.exit(0));
}
