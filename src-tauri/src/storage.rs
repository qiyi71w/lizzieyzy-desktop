//! The storage roots ([`StorageRoots`]) where the application places files outside the core: the
//! web views' data directory.

use lizzie_core::storage::StorageRoots;
use tauri::Manager;

/// Opens a program window's or child's web view with its data in the WebView data directory of
/// the storage roots ([`StorageRoots::webview_data`]); without one, the web view's own default.
pub(crate) trait WebviewData<R: tauri::Runtime>: Sized {
    fn webview_data(self, app: &impl Manager<R>) -> Self;
}

fn data_directory<R: tauri::Runtime>(app: &impl Manager<R>) -> Option<std::path::PathBuf> {
    app.state::<StorageRoots>().webview_data.clone()
}

impl<'a, R: tauri::Runtime, M: Manager<R>> WebviewData<R> for tauri::WebviewWindowBuilder<'a, R, M> {
    fn webview_data(self, app: &impl Manager<R>) -> Self {
        match data_directory(app) {
            Some(dir) => self.data_directory(dir),
            None => self,
        }
    }
}

impl<R: tauri::Runtime> WebviewData<R> for tauri::webview::WebviewBuilder<R> {
    fn webview_data(self, app: &impl Manager<R>) -> Self {
        match data_directory(app) {
            Some(dir) => self.data_directory(dir),
            None => self,
        }
    }
}
