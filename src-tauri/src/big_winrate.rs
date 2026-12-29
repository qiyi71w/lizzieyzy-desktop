//! 黑白胜率大字 (Java `BigWinrateWindow`, a JDialog owned by the main frame): a resizable
//! window showing Black's and White's win rates in large figures. The main window opens and closes
//! it from 显示 > 黑白胜率大字, feeds it what to show and applies its 窗口置顶. Its bounds are kept
//! with its settings when it closes and when the application exits; closing it ends its page, so
//! nothing it listened to or timed outlives it.
use lizzie_core::api::{ApiError, ErrorKind};
use lizzie_core::settings::BigWinrateSettings;
use lizzie_core::workbench::Workbench;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use crate::appearance::Grounded;
use crate::storage::WebviewData;

use super::{Shared, State};

pub(super) const LABEL: &str = "big-winrate";
/// The window's close box closed it; the main window stops feeding it.
const CLOSED_EVENT: &str = "big-winrate-closed";
/// Java's first size, the whole window's (`setSize(520, 260)`), in logical pixels.
const DEFAULT_OUTER: [i32; 2] = [520, 260];
/// The smallest content: Java reads smaller bounds back as too small to use (`BigWinrateSettings`).
const MIN_INNER: (f64, f64) = (120.0, 60.0);
/// How much of saved bounds must lie on a screen that is still there (Java `onScreen`).
const VISIBLE: (f64, f64) = (80.0, 40.0);
fn unavailable(e: tauri::Error) -> ApiError {
    ApiError::new(ErrorKind::Unavailable, format!("opening the large win rates window failed: {e}"))
}

/// `toggleBigWinrateWindow`: opens the window, or closes the open one. Returns whether it is
/// open. Async: building a window inside a synchronous command deadlocks on Windows.
#[tauri::command]
pub(super) async fn toggle_big_winrate(app: AppHandle, state: tauri::State<'_, State>, title: String) -> Result<bool, ApiError> {
    if let Some(window) = app.get_webview_window(LABEL) {
        record(&state, &window);
        let _ = window.destroy();
        return Ok(false);
    }
    build(&app, &state, title)?;
    Ok(true)
}

/// `new BigWinrateWindow(owner, …)`: owned by the main window, at the bounds it last had while
/// enough of them lies on a screen; saved bounds off every screen come back to the primary
/// screen's corner, as the program's other tool windows do; without saved bounds, Java's size
/// centred on the main window (`setLocationRelativeTo(owner)`).
fn build(app: &AppHandle, shared: &Shared, title: String) -> Result<(), ApiError> {
    let settings = shared.workbench.lock().unwrap().config().big_winrate;
    let main = app.get_webview_window("main");
    let (at, outer) = match settings.window_bounds() {
        Some([x, y, w, h]) => {
            let size = (f64::from(w), f64::from(h));
            let at = (f64::from(x), f64::from(y));
            if on_screen(app, at, size) { (Some(at), [w, h]) } else { (primary_corner(app), [w, h]) }
        }
        None => (main.as_ref().and_then(|m| centred(m, DEFAULT_OUTER)), DEFAULT_OUTER),
    };
    // The product bar occupies part of the client area. A saved native frame belongs
    // to the old window and does not reduce the new window's whole size.
    let mut builder = super::window_frame::builder(app, LABEL, "bigwinrate.html").map_err(unavailable)?
        .grounded(app)
        .webview_data(app)
        .title(title)
        .inner_size(f64::from(outer[0]), f64::from(outer[1]))
        .min_inner_size(MIN_INNER.0, MIN_INNER.1)
        .always_on_top(settings.on_top)
        .disable_drag_drop_handler();
    if let Some((x, y)) = at {
        builder = builder.position(x, y);
    }
    if let Some(main) = &main {
        builder = builder.parent(main).map_err(unavailable)?;
    }
    let position = at.map(|(x, y)| tauri::LogicalPosition::new(x, y).into());
    let window = super::window_frame::open_at(builder, position).map_err(unavailable)?;
    // Even without a title bar Windows reserves an invisible resize frame.
    // Measure this HWND at its current DPI, not the frame of the previous run.
    #[cfg(target_os = "windows")]
    {
        let scale = window.scale_factor().map_err(unavailable)?;
        let whole = window.outer_size().map_err(unavailable)?;
        let client = window.inner_size().map_err(unavailable)?;
        // window_bounds already checked the whole-window minimum. Applying it
        // again to the client would grow the smallest saved window by its frame.
        let inner = |logical: i32, total: u32, content: u32| {
            let pixels = (f64::from(logical) * scale).round() as u32;
            pixels.saturating_sub(total.saturating_sub(content))
        };
        window.set_size(tauri::PhysicalSize::new(
            inner(outer[0], whole.width, client.width),
            inner(outer[1], whole.height, client.height),
        )).map_err(unavailable)?;
    }
    // On macOS the runtime sets the floating level before it makes the window a child of the main
    // window, and AppKit gives a child its parent's level: a window opened with 窗口置顶 would be an
    // ordinary one. The saved setting goes through the same switch as the right-click menu's, now
    // that the window is a child. Elsewhere the window was created on top already.
    #[cfg(target_os = "macos")]
    if settings.on_top {
        super::on_top::switch(&window, true)?;
    }
    let _ = window.set_focus();
    Ok(())
}

/// The top-left corner that centres a window of `outer` (logical) on `main`.
fn centred(main: &WebviewWindow, outer: [i32; 2]) -> Option<(f64, f64)> {
    let scale = main.scale_factor().ok()?;
    let at = main.outer_position().ok()?.to_logical::<f64>(scale);
    let size = main.outer_size().ok()?.to_logical::<f64>(scale);
    Some((at.x + (size.width - f64::from(outer[0])) / 2.0, at.y + (size.height - f64::from(outer[1])) / 2.0))
}

/// Whether at least 80 x 40 of the bounds (logical) lies on one of the screens.
fn on_screen(app: &AppHandle, at: (f64, f64), size: (f64, f64)) -> bool {
    let Ok(monitors) = app.available_monitors() else { return true };
    monitors.iter().any(|m| {
        let scale = m.scale_factor();
        let p = m.position().to_logical::<f64>(scale);
        let s = m.size().to_logical::<f64>(scale);
        let w = (at.0 + size.0).min(p.x + s.width) - at.0.max(p.x);
        let h = (at.1 + size.1).min(p.y + s.height) - at.1.max(p.y);
        w >= VISIBLE.0 && h >= VISIBLE.1
    })
}

/// The primary screen's top-left corner (logical), where saved bounds off every screen go.
fn primary_corner(app: &AppHandle) -> Option<(f64, f64)> {
    let m = app.primary_monitor().ok().flatten()?;
    let p = m.position().to_logical::<f64>(m.scale_factor());
    Some((p.x, p.y))
}

/// The window's position, whole size and content in logical pixels.
fn measure(window: &WebviewWindow) -> Option<([i32; 2], [i32; 2], [i32; 2])> {
    let scale = window.scale_factor().ok()?;
    let at = window.outer_position().ok()?.to_logical::<i32>(scale);
    let size = window.outer_size().ok()?.to_logical::<i32>(scale);
    // The content: on Linux the page's allocation, as for the main window's placement (GTK's own
    // size there includes its header bar and shadow on Wayland).
    #[cfg(target_os = "linux")]
    let content = window.as_ref().bounds().ok()?.size.to_logical::<i32>(scale);
    #[cfg(not(target_os = "linux"))]
    let content = window.inner_size().ok()?.to_logical::<i32>(scale);
    Some(([at.x, at.y], [size.width, size.height], [content.width, content.height]))
}

/// Record the whole window in logical pixels, including the product bar.
fn bounds(window: &WebviewWindow) -> Option<([i32; 4], [i32; 2])> {
    let (at, [w, h], content) = measure(window)?;
    Some(([at[0], at[1], w, h], BigWinrateSettings::frame_of([w, h], content)))
}

fn record(shared: &Shared, window: &WebviewWindow) {
    let Some((b, frame)) = bounds(window) else { return };
    let result = shared.workbench.lock().unwrap().record_big_winrate_bounds(b, frame);
    if result.is_err() {
        shared.log.warn(lizzie_core::diagnostics::journal::Notice::WindowFailed);
    }
}

/// The close box (before the window goes): its bounds are kept and the main window is told.
pub(super) fn closing(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        record(&app.state::<State>(), &window);
    }
    let _ = app.emit_to("main", CLOSED_EVENT, ());
}

/// At exit: the open window's bounds.
pub(super) fn capture(app: &AppHandle, shared: &Shared, wb: &mut Workbench) {
    let Some((b, frame)) = app.get_webview_window(LABEL).as_ref().and_then(bounds) else { return };
    if wb.record_big_winrate_bounds(b, frame).is_err() {
        shared.log.warn(lizzie_core::diagnostics::journal::Notice::WindowFailed);
    }
}
