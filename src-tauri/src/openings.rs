//! 开局库 files: the system chooser, reading the chosen file for the core's import (off the UI
//! thread and outside the workbench lock), and the built-in library's licence for 查看许可.
use crate::{publish, State};
use lizzie_core::api::{ApiError, CommandResult, ErrorKind, OpeningLibraryCommand};
use lizzie_core::record::GomokuRule;
use tauri::AppHandle;

fn error(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(ErrorKind::Io, e.to_string())
}

/// The system chooser for one library file (text or SGF), titled `title`, its filter named
/// `filter`; null when cancelled.
#[tauri::command]
pub async fn opening_library_choose(
    app: AppHandle,
    state: tauri::State<'_, State>,
    title: String,
    filter: String,
) -> Result<Option<String>, ApiError> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app.dialog().clone();
    let last_folder = state.inner().workbench.lock().unwrap().persisted().last_folder.clone();
    let start = crate::chooser_start(&app, last_folder);
    tauri::async_runtime::spawn_blocking(move || {
        let mut builder = dialog.file().set_title(title).add_filter(filter, &["txt", "TXT", "sgf", "SGF"]);
        if let Some(start) = start {
            builder = builder.set_directory(start);
        }
        builder.blocking_pick_file().and_then(|file| file.into_path().ok()).map(|path| path.to_string_lossy().into_owned())
    })
    .await
    .map_err(error)
}

/// 导入…: the file at `path` imported with `rule` for a file that names none (see
/// [`OpeningLibraryCommand::Import`]); the core keeps only the file's name.
#[tauri::command]
pub async fn import_opening_library(
    app: AppHandle,
    state: tauri::State<'_, State>,
    path: String,
    rule: Option<GomokuRule>,
) -> Result<CommandResult, ApiError> {
    let shared = state.inner().clone();
    let file = std::path::PathBuf::from(&path);
    let file_name = file.file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
    let bytes = tauri::async_runtime::spawn_blocking(move || std::fs::read(&file))
        .await
        .map_err(error)?
        .map_err(|e| error(format!("{path}: {e}")))?;
    let result = shared
        .workbench
        .lock()
        .unwrap()
        .opening_library(OpeningLibraryCommand::Import { file_name, bytes, rule })?;
    publish(&app, &shared);
    Ok(result)
}

/// 查看许可: the built-in library's licence text.
#[tauri::command]
pub fn opening_library_license() -> &'static str {
    lizzie_core::openings::BUILTIN_LICENSE
}
