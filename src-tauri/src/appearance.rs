//! Read-only image transport and system font discovery. Work is done off the UI thread and
//! outside the workbench lock. IPC returns decoded image bytes as data URLs: no blanket asset
//! protocol scope is needed for either user themes or the rest of the filesystem. Also the
//! native side of 外观模式: the app theme and the ground windows open in.
use lizzie_core::appearance::{self, AppearanceCatalog, AppearanceSettings, ThemeImages, ThemeSettings};
use tauri::Manager;
use crate::{State, ApiError, ErrorKind};

fn error(e: impl std::fmt::Display) -> ApiError { ApiError::new(ErrorKind::Io,format!("appearance: {e}")) }

/// The window ground the workbench page last reported (its bars' colour, design/theme.ts).
#[derive(Default)]
pub(crate) struct Ground(std::sync::Mutex<Option<tauri::window::Color>>);

/// The program webviews that take the ground: all but the 弈客 web page, which keeps its own,
/// and the transparent 同步 overlay, whose clear parts must show the board under it.
fn takes_ground(label:&str) -> bool { label!=crate::yike_browser::PAGE && label!=crate::floatboard::LABEL }

/// 外观模式 from the workbench page: every program window and webview takes `ground` now, and
/// the native window parts (the macOS title bar, GTK dialogs) follow `theme`, "light" or "dark",
/// or the system's when it is absent.
#[tauri::command]
pub fn set_window_appearance(app:tauri::AppHandle, ground:[u8;3], theme:Option<String>) {
    let color=tauri::window::Color(ground[0],ground[1],ground[2],255);
    *app.state::<Ground>().0.lock().unwrap()=Some(color);
    for (label,window) in app.windows() {
        if label!=crate::floatboard::LABEL { let _=window.set_background_color(Some(color)); }
    }
    for (label,webview) in app.webviews() {
        if takes_ground(&label) { let _=webview.set_background_color(Some(color)); }
    }
    app.set_theme(match theme.as_deref() { Some("dark")=>Some(tauri::Theme::Dark), Some("light")=>Some(tauri::Theme::Light), _=>None });
}

/// Opens a program window or webview in the reported ground, window and webview alike, so its
/// first frame shows the interface theme's ground rather than white before the page paints.
pub(crate) trait Grounded<R:tauri::Runtime>: Sized {
    fn grounded(self, app:&impl Manager<R>) -> Self;
}

fn ground<R:tauri::Runtime>(app:&impl Manager<R>) -> Option<tauri::window::Color> {
    *app.state::<Ground>().0.lock().unwrap()
}

impl<'a,R:tauri::Runtime,M:Manager<R>> Grounded<R> for tauri::WebviewWindowBuilder<'a,R,M> {
    fn grounded(self, app:&impl Manager<R>) -> Self {
        match ground(app) { Some(color)=>self.background_color(color), None=>self }
    }
}

impl<R:tauri::Runtime> Grounded<R> for tauri::webview::WebviewBuilder<R> {
    fn grounded(self, app:&impl Manager<R>) -> Self {
        match ground(app) { Some(color)=>self.background_color(color), None=>self }
    }
}

impl<'a,R:tauri::Runtime,M:Manager<R>> Grounded<R> for tauri::window::WindowBuilder<'a,R,M> {
    fn grounded(self, app:&impl Manager<R>) -> Self {
        match ground(app) { Some(color)=>self.background_color(color), None=>self }
    }
}

#[tauri::command]
pub async fn appearance_catalog(state:tauri::State<'_,State>) -> Result<AppearanceCatalog,ApiError> {
    let (storage,defaults) = { let wb=state.workbench.lock().unwrap(); (wb.storage().clone(),wb.config().appearance_defaults.clone()) };
    tauri::async_runtime::spawn_blocking(move || {
        // ConfigDialog2.java:4513-4520: GraphicsEnvironment.getAvailableFontFamilyNames.
        let mut db=fontdb::Database::new(); db.load_system_fonts();
        let mut fonts:Vec<String>=db.faces().flat_map(|face|face.families.iter().map(|(name,_)|name.clone())).collect();
        fonts.sort_by_key(|s|s.to_lowercase()); fonts.dedup();
        fonts.retain(|s|s!="Lizzie Default" && s!="Dialog.plain"); fonts.insert(0,"Dialog.plain".into()); fonts.insert(0,"Lizzie Default".into());
        AppearanceCatalog {themes:appearance::catalog(&storage,&defaults),fonts,boards:appearance::shipped_boards(),stones:appearance::shipped_stones()}
    }).await.map_err(error)
}
#[tauri::command]
pub async fn appearance_images(state:tauri::State<'_,State>,settings:AppearanceSettings,theme:ThemeSettings) -> Result<ThemeImages,ApiError> {
    let storage=state.workbench.lock().unwrap().storage().clone();
    tauri::async_runtime::spawn_blocking(move ||appearance::images(&storage,&settings,&theme)).await.map_err(error)
}

#[tauri::command]
pub async fn appearance_choose_image(app:tauri::AppHandle) -> Result<Option<String>,ApiError> {
    use tauri_plugin_dialog::DialogExt;
    let dialog=app.dialog().clone();
    // Menu.java:7049-7058: FILES_ONLY, with cancellation leaving settings untouched.
    tauri::async_runtime::spawn_blocking(move || {
        dialog.file().blocking_pick_file().and_then(|file|file.into_path().ok()).map(|path|path.to_string_lossy().into_owned())
    }).await.map_err(error)
}

#[tauri::command]
pub async fn strength_choose_model(app:tauri::AppHandle,title:String) -> Result<Option<String>,ApiError> {
    use tauri_plugin_dialog::DialogExt;
    let dialog=app.dialog().clone();
    tauri::async_runtime::spawn_blocking(move || {
        dialog.file().set_title(title).add_filter("XGBoost strength model (*.json, *.zip)",&["json","zip"])
            .blocking_pick_file().and_then(|file|file.into_path().ok()).map(|path|path.to_string_lossy().into_owned())
    }).await.map_err(error)
}
