//! 在线棋谱: the one window holding 打开在线链接, 弈客直播中心, 野狐棋谱, 腾讯棋谱 and OGS 棋谱 as
//! tabs (online.html). Like the main window it draws its own title bar on Windows and Linux and
//! keeps the system's window buttons over its bar on macOS. Each entry opens the window at its tab,
//! or brings the open window forward and switches to that tab.
use std::sync::Mutex;

use lizzie_core::api::{ApiError, ErrorKind};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::appearance::Grounded;
use crate::storage::WebviewData;

/// The window label.
pub const WINDOW: &str = "online-kifu";
/// Platform → window: the [`Request`] of an opening while the window exists.
const TAB_EVENT: &str = "online-kifu-tab";
/// Platform → window: the window was closed ([`closing`]).
const CLOSED_EVENT: &str = "online-kifu-closed";

/// What an entry asks of the window: the tab to show, and the interface language with the
/// window's title in it, which the page needs before any tab's data arrives.
#[derive(Clone, Serialize, Deserialize)]
pub struct Request {
    tab: String,
    language: String,
    title: String,
}

/// The latest request, which a page that has just loaded asks for ([`online_kifu_request`]): an
/// opening while it loads would otherwise send its tab before the page listens.
#[derive(Default)]
pub struct Adapter {
    request: Mutex<Option<Request>>,
}

/// Opens the window at `request`'s tab, or brings it forward (also from minimized or hidden) and
/// switches it there: 980 × 680 centred on the main window and kept on the screen, on top while
/// the main window's 总在最前 is on (`presentWindow`). Async: building a window inside a
/// synchronous command deadlocks on Windows.
#[tauri::command]
pub async fn open_online_kifu(app: AppHandle, request: Request, on_top: bool) -> Result<(), ApiError> {
    *app.state::<Adapter>().request.lock().unwrap() = Some(request.clone());
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.set_title(&request.title);
        let _ = window.emit_to(WINDOW, TAB_EVENT, &request);
        let _ = window.set_always_on_top(on_top);
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let (mut width, mut height) = (980.0_f64, 680.0_f64);
    let main = app.get_webview_window("main");
    let mut position = None;
    let mut bounds = None;
    if let Some(main) = &main {
        if let (Ok(scale), Ok(pos), Ok(size)) = (main.scale_factor(), main.outer_position(), main.outer_size()) {
            let (pos, size) = (pos.to_logical::<f64>(scale), size.to_logical::<f64>(scale));
            position = Some((pos.x, pos.y, size.width, size.height));
        }
        if let Ok(Some(monitor)) = main.current_monitor() {
            let work = monitor.work_area();
            let scale = monitor.scale_factor();
            let (origin, size) = (work.position.to_logical::<f64>(scale), work.size.to_logical::<f64>(scale));
            width = width.min(size.width.max(1.0));
            height = height.min(size.height.max(1.0));
            bounds = Some((origin.x, origin.y, size.width, size.height));
        }
    }
    let mut builder = WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::App("online.html".into()))
        .grounded(&app)
        .webview_data(&app)
        .title(&request.title)
        .inner_size(width, height)
        .min_inner_size(520.0, 400.0)
        .resizable(true)
        .always_on_top(on_top)
        .disable_drag_drop_handler();
    // The page's window bar is the title bar, as on the main window.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        builder = builder.decorations(false);
    }
    #[cfg(target_os = "macos")]
    {
        builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
    }
    if let Some((x, y, w, h)) = position.or(bounds) {
        let (mut x, mut y) = (x + (w - width) / 2.0, y + (h - height) / 2.0);
        if let Some((bx, by, bw, bh)) = bounds {
            x = x.clamp(bx, (bx + bw - width).max(bx));
            y = y.clamp(by, (by + bh - height).max(by));
        }
        builder = builder.position(x, y);
    }
    builder
        .build()
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, format!("opening the online kifu window failed: {e}")))?;
    Ok(())
}

/// The latest opening's request, for a page that has just started listening.
#[tauri::command]
pub fn online_kifu_request(app: AppHandle) -> Option<Request> {
    app.state::<Adapter>().request.lock().unwrap().clone()
}

/// The window closes (its close box, Escape, 打开棋谱后此窗口 关闭, or 打开 / 中断 on 链接): it
/// hides, keeping every tab as it is for the next opening (a JFrame's HIDE_ON_CLOSE), except OGS
/// 棋谱, whose Java window is disposed: its request is cancelled and it starts empty next time,
/// the page clearing its field when it hears [`CLOSED_EVENT`].
pub fn closing(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.hide();
        let _ = window.emit_to(WINDOW, CLOSED_EVENT, ());
    }
    crate::ogs_kifu::window_closed(app);
}

/// After a record opened from a tab (野狐's `completeFoxKifuLoad`, 腾讯's, OGS's) or a link was
/// followed: 打开棋谱后此窗口 最小化 minimizes the window, 关闭 closes it ([`closing`]); then the
/// main window comes forward.
#[tauri::command]
pub fn online_kifu_opened(app: AppHandle, minimize: bool, close: bool) {
    if minimize {
        if let Some(window) = app.get_webview_window(WINDOW) {
            let _ = window.minimize();
        }
    } else if close {
        closing(&app);
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
}
