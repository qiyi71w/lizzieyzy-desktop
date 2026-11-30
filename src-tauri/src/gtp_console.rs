//! GTP 控制台 (Java `GtpConsolePane`, a non-modal JDialog owned by the main frame): a decorated,
//! resizable window of its own, so it can be moved off the main window and onto another screen.
//! It is built at its first opening and afterwards hidden and shown again; its close box hides it
//! and the text it shows stays. Its bounds and whether it is shown are kept when it is hidden and
//! at exit, and a console shown at exit opens again at the next start. A first opening, and saved
//! bounds that no longer lie on a screen, place it inside the main window's bottom right corner,
//! where the console used to open over the workbench.
use lizzie_core::api::{ApiError, ErrorKind};
use lizzie_core::settings::WindowPlacement;
use lizzie_core::workbench::Workbench;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use crate::appearance::Grounded;

use super::{Shared, State};

pub(super) const LABEL: &str = "gtp-console";
/// The console's close box hid it; the main window's menu check follows.
const CLOSED_EVENT: &str = "gtp-console-closed";
/// The content of a first opening (logical): the size the console had over the workbench.
const DEFAULT_INNER: (f64, f64) = (760.0, 420.0);
/// The smallest content (logical): a few output lines and the whole command row in the longest
/// language at the default type size.
const MIN_INNER: (f64, f64) = (480.0, 160.0);
/// A first opening's distance from the main window's right and bottom edges (logical), clear of
/// the bottom bar.
const INSET: (f64, f64) = (12.0, 52.0);
/// How much of saved bounds must lie on a screen (logical) for the console to open there.
const VISIBLE: (f64, f64) = (80.0, 40.0);

fn unavailable(e: tauri::Error) -> ApiError {
    ApiError::new(ErrorKind::Unavailable, format!("opening the GTP console failed: {e}"))
}

/// Opens the console, or shows and raises it (also from minimized) and gives it the keyboard.
/// Async: building a window inside a synchronous command deadlocks on Windows.
#[tauri::command]
pub(super) async fn show_gtp_console(app: AppHandle, state: tauri::State<'_, State>, title: String) -> Result<(), ApiError> {
    let Some(window) = app.get_webview_window(LABEL) else {
        return build(&app, &state, title);
    };
    let _ = window.set_title(&title);
    window.show().map_err(unavailable)?;
    let _ = window.unminimize();
    let _ = window.set_focus();
    Ok(())
}

/// Hides the shown console (Escape, or the menu, shortcut or a button while it is shown).
#[tauri::command]
pub(super) fn hide_gtp_console(app: AppHandle, state: tauri::State<'_, State>) {
    if let Some(window) = app.get_webview_window(LABEL).filter(|w| w.is_visible().unwrap_or(false)) {
        hide(&state, &window);
    }
}

/// Lizzie.java:1020-1021: the console shown when the application last closed opens again at
/// start. Returns whether it is shown.
#[tauri::command]
pub(super) async fn reopen_gtp_console(app: AppHandle, state: tauri::State<'_, State>, title: String) -> Result<bool, ApiError> {
    if let Some(window) = app.get_webview_window(LABEL) {
        return window.is_visible().map_err(unavailable);
    }
    if !state.workbench.lock().unwrap().persisted().gtp_console_open {
        return Ok(false);
    }
    build(&app, &state, title)?;
    Ok(true)
}

/// Owned by the main window, at the bounds it last had while enough of them lies on a screen;
/// otherwise inside the main window's bottom right corner, on the main window's screen.
fn build(app: &AppHandle, shared: &Shared, title: String) -> Result<(), ApiError> {
    let (saved, main_saved) = {
        let wb = shared.workbench.lock().unwrap();
        (wb.persisted().gtp_console, wb.persisted().window)
    };
    let main = app.get_webview_window("main");
    let scale = main.as_ref().and_then(|m| m.scale_factor().ok()).unwrap_or(1.0);
    let px = |v: f64| (v * scale).round() as i32;
    let screens: Vec<[i32; 4]> = app.available_monitors().unwrap_or_default().iter()
        .map(|m| [m.position().x, m.position().y, m.size().width as i32, m.size().height as i32])
        .collect();
    // Without the screens to check against, the saved bounds are used as they are.
    let placement = saved
        .and_then(|p| if screens.is_empty() { Some(p) } else { p.on_screens(&screens, [px(VISIBLE.0), px(VISIBLE.1)]) })
        .or_else(|| {
            let main = main.as_ref()?;
            // Right after start-up the main window may not know its size yet (GTK reports 1 x 1
            // until it is laid out): the bounds it was restored to stand in.
            let bounds = match (main.outer_position(), main.outer_size()) {
                (Ok(at), Ok(size)) if size.width > 1 && size.height > 1 => [at.x, at.y, size.width as i32, size.height as i32],
                _ => main_saved.map(|p| [p.x, p.y, p.width as i32, p.height as i32])?,
            };
            let area = main.current_monitor().ok().flatten().map(|m| {
                let work = m.work_area();
                [work.position.x, work.position.y, work.size.width as i32, work.size.height as i32]
            });
            let inner = [px(DEFAULT_INNER.0) as u32, px(DEFAULT_INNER.1) as u32];
            Some(WindowPlacement::main_corner(bounds, area, inner, [px(INSET.0), px(INSET.1)]))
        });
    let (width, height) = placement.map_or(DEFAULT_INNER, |p| (f64::from(p.width) / scale, f64::from(p.height) / scale));
    // The position goes to the builder: a window manager may place a mapped window again over a
    // later move.
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("gtpconsole.html".into()))
        .grounded(app)
        .title(title)
        .inner_size(width.max(MIN_INNER.0), height.max(MIN_INNER.1))
        .min_inner_size(MIN_INNER.0, MIN_INNER.1)
        .decorations(true)
        .resizable(true)
        .always_on_top(false)
        .disable_drag_drop_handler();
    if let Some(p) = placement {
        builder = builder.position(f64::from(p.x) / scale, f64::from(p.y) / scale);
    }
    if let Some(main) = &main {
        builder = builder.parent(main).map_err(unavailable)?;
    }
    let window = builder.build().map_err(unavailable)?;
    if placement.is_some_and(|p| p.maximized) {
        let _ = window.maximize();
    }
    let _ = window.set_focus();
    Ok(())
}

/// Hides the console, keeping its bounds for the next opening and the next start.
fn hide(shared: &Shared, window: &WebviewWindow) {
    let mut wb = shared.workbench.lock().unwrap();
    let placement = super::window_placement(window, wb.persisted().gtp_console);
    if let Err(error) = wb.record_gtp_console(placement, false) {
        shared.log.warn(&error.message);
    }
    drop(wb);
    let _ = window.hide();
}

/// The close box hides the console (GtpConsolePane windowClosing → toggleGtpConsole) and the main
/// window is told.
pub(super) fn closing(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        hide(&app.state::<State>(), &window);
        let _ = app.emit_to("main", CLOSED_EVENT, ());
    }
}

/// At exit (Config.persist): the shown console's bounds and whether it is shown. A hidden
/// console's bounds were kept when it was hidden; one not opened this session changes nothing.
pub(super) fn capture(app: &AppHandle, shared: &Shared, wb: &mut Workbench) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let shown = window.is_visible().unwrap_or(false);
    let placement = if shown { super::window_placement(&window, wb.persisted().gtp_console) } else { None };
    if let Err(error) = wb.record_gtp_console(placement, shown) {
        shared.log.warn(&error.message);
    }
}
