//! 独立棋局控制面板 (Java `Controller`, a JDialog owned by the main frame): a resizable
//! window that is not always on top. It is built at its first opening and afterwards hidden and
//! shown again (`LizzieFrame.openController`); its close box hides it. Its bounds are kept for the
//! next opening and written at exit; whether it is shown at exit is kept for the next start.
use lizzie_core::api::{ApiError, ErrorKind};
use lizzie_core::workbench::Workbench;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use crate::appearance::Grounded;
use crate::storage::WebviewData;

use super::{Shared, State};

pub(super) const LABEL: &str = "control-panel";
/// The panel's close box hid it; the main window's menu check follows.
const CLOSED_EVENT: &str = "control-panel-closed";
/// `Lizzie.setFrameSize(500, 460)` at scale 1 (Lizzie.java:898-907): a 510 x 470 window.
const DEFAULT_OUTER: (f64, f64) = (510.0, 470.0);

fn unavailable(e: tauri::Error) -> ApiError {
    ApiError::new(ErrorKind::Unavailable, format!("opening the control panel failed: {e}"))
}

/// `openController`: builds the panel, or hides the shown one and shows the hidden one. Returns
/// whether it is shown. Async: building a window inside a synchronous command deadlocks on Windows.
#[tauri::command]
pub(super) async fn toggle_control_panel(app: AppHandle, state: tauri::State<'_, State>, title: String) -> Result<bool, ApiError> {
    let Some(window) = app.get_webview_window(LABEL) else {
        build(&app, &state, title)?;
        return Ok(true);
    };
    if window.is_visible().map_err(unavailable)? {
        hide(&state, &window);
        return Ok(false);
    }
    super::owned::show(&window).map_err(unavailable)?;
    let _ = window.set_focus();
    Ok(true)
}

/// Lizzie.java:1026-1029: the panel shown when the application last closed opens again at start.
/// Returns whether it is shown.
#[tauri::command]
pub(super) async fn reopen_control_panel(app: AppHandle, state: tauri::State<'_, State>, title: String) -> Result<bool, ApiError> {
    if let Some(window) = app.get_webview_window(LABEL) {
        return window.is_visible().map_err(unavailable);
    }
    if !state.workbench.lock().unwrap().config().ui.control_panel_open {
        return Ok(false);
    }
    build(&app, &state, title)?;
    Ok(true)
}

/// `new Controller(this)`: owned by the main window, at the bounds it last had, else Java's
/// default size centred on the main window (`setLocationRelativeTo(Lizzie.frame)`). The position
/// goes to the builder: a window manager may place a mapped window again over a later move.
fn build(app: &AppHandle, shared: &Shared, title: String) -> Result<(), ApiError> {
    let saved = shared.workbench.lock().unwrap().persisted().control_panel;
    let main = app.get_webview_window("main");
    let scale = main.as_ref().and_then(|m| m.scale_factor().ok()).unwrap_or(1.0);
    #[cfg(not(target_os = "windows"))]
    let outer = PhysicalSize::new((DEFAULT_OUTER.0 * scale) as u32, (DEFAULT_OUTER.1 * scale) as u32);
    #[cfg(target_os = "windows")]
    let outer = tauri::LogicalSize::new(DEFAULT_OUTER.0, DEFAULT_OUTER.1).to_physical::<u32>(scale);
    let (position, size) = match saved {
        // The placement's size is the content's, as `super::window_placement` reads it.
        Some(p) => (Some(PhysicalPosition::new(p.x, p.y)), PhysicalSize::new(p.width.max(1), p.height.max(1))),
        None => {
            let centred = main.as_ref().and_then(|m| Some((m.outer_position().ok()?, m.outer_size().ok()?))).map(|(at, size)| {
                PhysicalPosition::new(at.x + (size.width as i32 - outer.width as i32) / 2, at.y + (size.height as i32 - outer.height as i32) / 2)
            });
            (centred, outer)
        }
    };
    let mut builder = super::window_frame::builder(app, LABEL, "control.html").map_err(unavailable)?
        .grounded(app)
        .webview_data(app)
        .title(title)
        .inner_size(f64::from(size.width) / scale, f64::from(size.height) / scale)
        .always_on_top(false)
        .disable_drag_drop_handler();
    if let Some(at) = position {
        builder = builder.position(f64::from(at.x) / scale, f64::from(at.y) / scale);
    }
    if let Some(main) = &main {
        builder = builder.parent(main).map_err(unavailable)?;
    }
    let window = super::window_frame::open_at(builder, position.map(Into::into)).map_err(unavailable)?;
    #[cfg(target_os = "windows")]
    {
        // Only the first opening specifies the whole window. Measure this HWND's
        // resize frame; subsequent placements already contain physical client pixels.
        let client = if saved.is_some() {
            size
        } else {
            let whole = window.outer_size().map_err(unavailable)?;
            let inner = window.inner_size().map_err(unavailable)?;
            PhysicalSize::new(
                outer.width.saturating_sub(whole.width.saturating_sub(inner.width)),
                outer.height.saturating_sub(whole.height.saturating_sub(inner.height)),
            )
        };
        window.set_size(client).map_err(unavailable)?;
    }
    let _ = window.set_focus();
    Ok(())
}

/// Hides the panel (its close box, or the menu / toolbar while it is shown), keeping its bounds
/// for the next opening.
fn hide(shared: &Shared, window: &WebviewWindow) {
    let mut wb = shared.workbench.lock().unwrap();
    let placement = super::window_placement(window, wb.persisted().control_panel);
    if wb.record_control_panel(placement, false).is_err() {
        shared.log.warn(lizzie_core::diagnostics::journal::Notice::WindowFailed);
    }
    drop(wb);
    let _ = window.hide();
}

/// The close box hides the panel (a JDialog's HIDE_ON_CLOSE) and the main window is told.
pub(super) fn closing(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        hide(&app.state::<State>(), &window);
        let _ = app.emit_to("main", CLOSED_EVENT, ());
    }
}

/// At exit (Config.persist, Lizzie.shutdown): the shown panel's bounds and whether it is shown.
/// A hidden panel's bounds were kept when it was hidden.
pub(super) fn capture(app: &AppHandle, shared: &Shared, wb: &mut Workbench) {
    let window = app.get_webview_window(LABEL).filter(|w| w.is_visible().unwrap_or(false));
    let placement = window.as_ref().and_then(|w| super::window_placement(w, wb.persisted().control_panel));
    if wb.record_control_panel(placement, window.is_some()).is_err() {
        shared.log.warn(lizzie_core::diagnostics::journal::Notice::WindowFailed);
    }
}
