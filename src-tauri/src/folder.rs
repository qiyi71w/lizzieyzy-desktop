//! 存放位置 ([`lizzie_core::workbench`]'s folder flow): the folder chooser, the file work of planning
//! and changing the 引擎与棋谱文件夹's location off the workbench lock, and the notice of a process
//! that starts while another one changes it.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use lizzie_core::api::{ApiError, CommandResult, ErrorKind, FolderCommand, FolderRefusal, FolderResult};
use lizzie_core::settings::Language;
use lizzie_core::storage::migration::SystemFiles;
use lizzie_core::workbench::{folder_changing_text, FolderStep};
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
        let ready = job.run(&SystemFiles, &mut |done, total| {
            if shown.is_none_or(|at| at.elapsed() >= Duration::from_millis(120)) {
                shown = Some(Instant::now());
                if shared.workbench.lock().unwrap().folder_progress(id, done, total) {
                    publish(app, shared);
                }
            }
        });
        let cleanup = shared.workbench.lock().unwrap().complete_folder_switch(id, ready, &SystemFiles);
        crate::check_launches(app, shared);
        publish(app, shared);
        if let Some(cleanup) = cleanup {
            cleanup.run(&SystemFiles);
        }
        // What this computer and the folder in use have, and how full it is.
        crate::resources::startup(app.clone(), shared.clone());
    }
    measure(app, shared);
    // The window was closed meanwhile and waits for the change to end.
    if shared.close_after_folder.swap(false, Ordering::SeqCst) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.close();
        }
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
