//! 打开图片 and 粘贴图片识图: a picture of a problem comes from a file the system chooser picks,
//! decoded by the core, or from the clipboard, decoded by the system; it is checked by the core
//! (`lizzie_core::tsumego::image`), and is held here while the page calibrates its grid
//! (`ui/src/tsumego/calibration`). The page asks for the stones at a grid as it changes, and for
//! the finished problem, which it then enters into 死活分析 like a screen capture's.

use std::io::Read;
use std::sync::{Arc, Mutex};

use lizzie_core::api::{ApiError, ErrorKind};
use lizzie_core::settings::CaptureSettings;
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::tsumego::image::{check_size, decode_image, DecodedImage, ImageRejection, PictureLoad, MAX_IMAGE_BYTES};
use lizzie_core::tsumego::recognize::{detect_grid, recognize, CalibrationGrid};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::State;

/// The picture being calibrated.
#[derive(Default)]
pub struct ImportedPicture(Mutex<Option<Arc<DecodedImage>>>);

fn unavailable(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorKind::Unavailable, message)
}

/// Holds a picture within bounds, with the grid found in it. Not on the UI thread.
fn hold(app: &AppHandle, decoded: Result<DecodedImage, ImageRejection>) -> PictureLoad {
    match decoded {
        Ok(image) => {
            let load = PictureLoad::Loaded {
                width: image.width,
                height: image.height,
                detected: detect_grid(&image.picture()),
            };
            *app.state::<ImportedPicture>().0.lock().unwrap() = Some(Arc::new(image));
            load
        }
        Err(reason) => PictureLoad::Rejected { reason },
    }
}

/// 打开图片: the system chooser for one PNG, JPEG, WebP or BMP file, which is read only when its
/// size is within bounds.
#[tauri::command]
pub async fn tsumego_image_open(app: AppHandle) -> Result<PictureLoad, ApiError> {
    let start_dir = app.state::<State>().workbench.lock().unwrap().persisted().last_folder.clone();
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut builder = dialog.file().add_filter(
            "PNG/JPEG/WebP/BMP (*.png, *.jpg, *.jpeg, *.webp, *.bmp)",
            &["png", "jpg", "jpeg", "webp", "bmp", "PNG", "JPG", "JPEG", "WEBP", "BMP"],
        );
        if let Some(dir) = start_dir.filter(|d| std::path::Path::new(d).is_dir()) {
            builder = builder.set_directory(dir);
        }
        builder.blocking_pick_file()
    })
    .await
    .map_err(|e| unavailable(e.to_string()))?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(PictureLoad::Cancelled);
    };
    let read = tauri::async_runtime::spawn_blocking(move || -> std::io::Result<Result<Vec<u8>, PictureLoad>> {
        let file = std::fs::File::open(&path)?;
        if let Err(reason) = check_size(file.metadata()?.len()) {
            return Ok(Err(PictureLoad::Rejected { reason }));
        }
        // A file that grew since is cut one byte past the limit, which the decoder refuses.
        let mut bytes = Vec::new();
        file.take(MAX_IMAGE_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        Ok(Ok(bytes))
    })
    .await
    .map_err(|e| unavailable(e.to_string()))?
    .map_err(|e| unavailable(e.to_string()))?;
    match read {
        Ok(bytes) => tauri::async_runtime::spawn_blocking(move || hold(&app, decode_image(&bytes)))
            .await
            .map_err(|e| unavailable(e.to_string())),
        Err(rejected) => Ok(rejected),
    }
}

/// What the clipboard gave 粘贴图片识图.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "type")]
pub enum Pasted {
    /// A picture, held for calibration or refused.
    Picture { load: PictureLoad },
    Text,
    /// Neither a picture nor text.
    Empty,
    /// The clipboard, or the picture it offers, did not arrive.
    Unreadable,
}

/// What a clipboard without a picture to take comes to: `image` is why it gave none.
fn without_picture(image: &arboard::Error, text: Result<String, arboard::Error>) -> Pasted {
    use arboard::Error::ContentNotAvailable;
    match (image, text) {
        (_, Ok(text)) if !text.is_empty() => Pasted::Text,
        (ContentNotAvailable, Ok(_) | Err(ContentNotAvailable)) => Pasted::Empty,
        _ => Pasted::Unreadable,
    }
}

/// 粘贴图片识图: the picture on the system clipboard, else what is there instead. Read here and not
/// by the page, which may only while its own window has the keyboard: 死活分析's may have it.
#[tauri::command]
pub async fn tsumego_image_paste(app: AppHandle) -> Result<Pasted, ApiError> {
    // What this program itself copied is handed over by the UI thread.
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(mut clipboard) = arboard::Clipboard::new() else { return Pasted::Unreadable; };
        match clipboard.get_image() {
            Ok(image) => {
                let side = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
                let image = DecodedImage::from_rgba(side(image.width), side(image.height), image.bytes.into_owned());
                Pasted::Picture { load: hold(&app, image) }
            }
            Err(error) => without_picture(&error, clipboard.get_text()),
        }
    })
    .await
    .map_err(|e| unavailable(e.to_string()))
}

fn held(app: &AppHandle) -> Option<Arc<DecodedImage>> {
    app.state::<ImportedPicture>().0.lock().unwrap().clone()
}

/// A picture as the calibration layer reads it: width and height (little-endian `u32`), then
/// RGBA pixels.
pub(crate) fn picture_response(image: &DecodedImage) -> Response {
    let mut bytes = Vec::with_capacity(8 + image.rgba.len());
    bytes.extend_from_slice(&image.width.to_le_bytes());
    bytes.extend_from_slice(&image.height.to_le_bytes());
    bytes.extend_from_slice(&image.rgba);
    Response::new(bytes)
}

/// The stones of `image` at `grid` with `settings` (the calibration's sensitivity over the saved
/// thresholds), row-major; `None` for a grid that is no board.
pub(crate) async fn read_stones(
    image: Arc<DecodedImage>,
    grid: CalibrationGrid,
    settings: CaptureSettings,
) -> Option<Vec<u8>> {
    if !grid.is_valid() {
        return None;
    }
    tauri::async_runtime::spawn_blocking(move || recognize(&image.picture(), &grid, &settings))
        .await
        .ok()
}

/// Read stones and locate the final grid on the destination board.
pub(crate) async fn read_problem(
    app: &AppHandle,
    image: Option<Arc<DecodedImage>>,
    grid: CalibrationGrid,
    settings: CaptureSettings,
) -> Result<CapturedProblem, ApiError> {
    if !grid.is_valid() {
        return Err(ApiError::new(ErrorKind::InvalidArgument, "calibration grid"));
    }
    let image = image.ok_or_else(|| unavailable("no picture is being calibrated"))?;
    let size = app.state::<State>().workbench.lock().unwrap().capture_board_size(grid.columns, grid.rows);
    tauri::async_runtime::spawn_blocking(move || grid.problem(size, &image.picture(), &settings))
        .await
        .map_err(|e| unavailable(e.to_string()))
}

/// The held picture ([`picture_response`]).
#[tauri::command]
pub fn tsumego_image_picture(app: AppHandle) -> Result<Response, ApiError> {
    let image = held(&app).ok_or_else(|| unavailable("no picture is being calibrated"))?;
    Ok(picture_response(&image))
}

/// The stones read in the held picture ([`read_stones`]); `None` without one.
#[tauri::command]
pub async fn tsumego_image_preview(app: AppHandle, grid: CalibrationGrid, settings: CaptureSettings) -> Option<Vec<u8>> {
    read_stones(held(&app)?, grid, settings).await
}

/// The problem in the held picture ([`read_problem`]).
#[tauri::command]
pub async fn tsumego_image_problem(
    app: AppHandle,
    grid: CalibrationGrid,
    settings: CaptureSettings,
) -> Result<CapturedProblem, ApiError> {
    read_problem(&app, held(&app), grid, settings).await
}

/// The calibration ended (finished or cancelled): the picture is let go.
#[tauri::command]
pub fn tsumego_image_close(app: AppHandle) {
    app.state::<ImportedPicture>().0.lock().unwrap().take();
}

#[cfg(test)]
mod tests {
    use super::*;
    use arboard::Error::{ClipboardOccupied, ContentNotAvailable, ConversionFailure};

    #[test]
    fn a_clipboard_without_a_picture_is_text_empty_or_unreadable() {
        assert_eq!(without_picture(&ContentNotAvailable, Ok("(;B[dd])".into())), Pasted::Text);
        assert_eq!(without_picture(&ContentNotAvailable, Err(ContentNotAvailable)), Pasted::Empty);
        assert_eq!(without_picture(&ConversionFailure, Ok("(;B[dd])".into())), Pasted::Text, "its picture is damaged, its text is not");
        assert_eq!(without_picture(&ConversionFailure, Err(ContentNotAvailable)), Pasted::Unreadable);
        assert_eq!(without_picture(&ContentNotAvailable, Err(ClipboardOccupied)), Pasted::Unreadable);
        assert_eq!(without_picture(&ClipboardOccupied, Err(ClipboardOccupied)), Pasted::Unreadable);
    }
}
