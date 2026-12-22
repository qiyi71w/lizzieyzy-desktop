//! 落子声 and 读秒声 files: the file choosers and a read-only transport of an accepted file's
//! bytes, off the UI thread and outside the workbench lock. Only WAV and MP3 files up to the
//! core's size limit are returned, so this is no general file reader.
use crate::{ApiError, ErrorKind};

fn error(e: impl std::fmt::Display) -> ApiError { ApiError::new(ErrorKind::Io, format!("stone sound: {e}")) }

/// The bytes of the sound file at `path`; rejects with the core's text key of why it is not
/// accepted.
#[tauri::command]
pub async fn stone_sound_file(path: String) -> Result<tauri::ipc::Response, ApiError> {
    tauri::async_runtime::spawn_blocking(move || lizzie_core::stone_sound::read(std::path::Path::new(&path)))
        .await
        .map_err(error)?
        .map(|(bytes, _)| tauri::ipc::Response::new(bytes))
}

/// The system chooser for one sound file, titled `title`, with a `filter` named WAV and MP3
/// filter; null when cancelled.
#[tauri::command]
pub async fn stone_sound_choose(app: tauri::AppHandle, title: String, filter: String) -> Result<Option<String>, ApiError> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app.dialog().clone();
    tauri::async_runtime::spawn_blocking(move || {
        dialog.file().set_title(title).add_filter(filter, &["wav", "mp3"])
            .blocking_pick_file().and_then(|file| file.into_path().ok()).map(|path| path.to_string_lossy().into_owned())
    }).await.map_err(error)
}

/// The system chooser for multiple sound files (读秒声 batch import), titled `title`, with a
/// `filter` named WAV and MP3 filter; empty when cancelled.
#[tauri::command]
pub async fn stone_sound_choose_many(app: tauri::AppHandle, title: String, filter: String) -> Result<Vec<String>, ApiError> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app.dialog().clone();
    tauri::async_runtime::spawn_blocking(move || {
        dialog.file().set_title(title).add_filter(filter, &["wav", "mp3"])
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|file| file.into_path().ok())
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    }).await.map_err(error)
}
