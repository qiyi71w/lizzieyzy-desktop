//! 打开图片 and 粘贴图片识图: a picture of a problem comes from a file the system chooser picks or
//! from the clipboard image the page read, is checked and decoded by the core
//! (`lizzie_core::tsumego::image`), and is held here while the page calibrates its grid
//! (`ui/src/tsumego/calibration`). The page asks for the stones at a grid as it changes, and for
//! the finished problem, which it then enters into 死活分析 like a screen capture's.

use std::io::Read;
use std::sync::{Arc, Mutex};

use lizzie_core::api::{ApiError, ErrorKind};
use lizzie_core::settings::CaptureSettings;
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::tsumego::image::{check_size, decode_image, DecodedImage, PictureLoad, MAX_IMAGE_BYTES};
use lizzie_core::tsumego::recognize::{detect_grid, recognize, CalibrationGrid};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::State;

/// The picture being calibrated.
#[derive(Default)]
pub struct ImportedPicture(Mutex<Option<Arc<DecodedImage>>>);

fn unavailable(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorKind::Unavailable, message)
}

/// Decodes `bytes` off the UI threads and, when it is a picture within bounds, holds it with the
/// grid found in it.
async fn load(app: &AppHandle, bytes: Vec<u8>) -> Result<PictureLoad, ApiError> {
    let decoded = tauri::async_runtime::spawn_blocking(move || {
        decode_image(&bytes).map(|image| {
            let detected = detect_grid(&image.picture());
            (image, detected)
        })
    })
    .await
    .map_err(|e| unavailable(e.to_string()))?;
    Ok(match decoded {
        Ok((image, detected)) => {
            let load = PictureLoad::Loaded {
                width: image.width,
                height: image.height,
                detected,
            };
            *app.state::<ImportedPicture>().0.lock().unwrap() = Some(Arc::new(image));
            load
        }
        Err(reason) => PictureLoad::Rejected { reason },
    })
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
        Ok(bytes) => load(&app, bytes).await,
        Err(rejected) => Ok(rejected),
    }
}

/// 粘贴图片识图: the clipboard image the page read, as the raw body of the call.
#[tauri::command]
pub async fn tsumego_image_paste(app: AppHandle, request: Request<'_>) -> Result<PictureLoad, ApiError> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(ApiError::new(ErrorKind::InvalidArgument, "expected the picture's bytes"));
    };
    if let Err(reason) = check_size(bytes.len() as u64) {
        return Ok(PictureLoad::Rejected { reason });
    }
    load(&app, bytes.clone()).await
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

/// The finished calibration of `image`: the problem at `grid`, for the board corner `direction`.
pub(crate) async fn read_problem(
    image: Option<Arc<DecodedImage>>,
    grid: CalibrationGrid,
    direction: u8,
    settings: CaptureSettings,
) -> Result<CapturedProblem, ApiError> {
    if !grid.is_valid() || !(1..=4).contains(&direction) {
        return Err(ApiError::new(ErrorKind::InvalidArgument, "calibration grid"));
    }
    let image = image.ok_or_else(|| unavailable("no picture is being calibrated"))?;
    tauri::async_runtime::spawn_blocking(move || grid.problem(direction, &image.picture(), &settings))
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
    direction: u8,
    settings: CaptureSettings,
) -> Result<CapturedProblem, ApiError> {
    read_problem(held(&app), grid, direction, settings).await
}

/// The calibration ended (finished or cancelled): the picture is let go.
#[tauri::command]
pub fn tsumego_image_close(app: AppHandle) {
    app.state::<ImportedPicture>().0.lock().unwrap().take();
}
