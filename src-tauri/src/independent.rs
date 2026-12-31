//! Native floating board lifetime and Java outer-window placement.
use lizzie_core::api::{ApiError, ErrorKind};
use lizzie_core::layout::{CustomLayout, Format};
use lizzie_core::settings::{IndependentBoard, WindowPlacement};
use lizzie_core::workbench::Workbench;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use crate::appearance::Grounded;
use crate::storage::WebviewData;
use super::{Shared, State};

pub(super) const MAIN: &str = "independent-main";
pub(super) const SUB: &str = "independent-sub";
/// The main window's notice that applying a layout could not place its windows; the payload is
/// the layout's name (layoutSettings.ts).
const PLACEMENT_FAILED_EVENT: &str = "layout-placement-failed";
/// The floating boards' input to the main window (independentModel.ts INDEPENDENT_INPUT_EVENT).
const INPUT_EVENT: &str = "independent-board-input";

pub(super) fn board(label: &str) -> Option<IndependentBoard> {
    match label { MAIN => Some(IndependentBoard::Main), SUB => Some(IndependentBoard::Sub), _ => None }
}
fn label(board: IndependentBoard) -> &'static str {
    match board { IndependentBoard::Main => MAIN, IndependentBoard::Sub => SUB }
}
fn placement(window: &WebviewWindow) -> Option<WindowPlacement> {
    let pos = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    Some(WindowPlacement { x: pos.x, y: pos.y, width: size.width, height: size.height, maximized: false })
}
pub(super) fn capture(app: &AppHandle, wb: &mut Workbench) -> Result<(), ApiError> {
    for board in [IndependentBoard::Main, IndependentBoard::Sub] {
        if let Some(window) = app.get_webview_window(label(board)) {
            wb.record_independent_board(board, placement(&window))?;
        }
    }
    Ok(())
}
pub(super) fn close(app: &AppHandle, shared: &Shared, board: IndependentBoard) -> Result<bool, ApiError> {
    let (done, restore, toolbar) = {
        let mut wb = shared.workbench.lock().unwrap();
        capture(app, &mut wb)?;
        let restore = board == IndependentBoard::Main && wb.config().layouts.current().format == Format::FloatBoard;
        let toolbar = wb.persisted().bottom_toolbar;
        (wb.close_independent_board(board)?, restore, toolbar)
    };
    if restore {
        if let Some(window) = app.get_webview_window("main") {
            if !window.is_maximized().unwrap_or(false) {
                if let (Some(mut p), Ok(scale)) = (placement(&window), window.scale_factor()) {
                    let bar = match toolbar { lizzie_core::settings::BottomToolbar::Hidden => 0.0,
                        lizzie_core::settings::BottomToolbar::Simple => 26.0 };
                    p.width = ((f64::from(p.height) - bar * scale) * 1.65).max(1.0) as u32;
                    if set_outer(&window, p, true).is_err() { shared.log.warn(lizzie_core::diagnostics::journal::Notice::WindowFailed); }
                }
            }
        }
    }
    Ok(done)
}

/// Asks the main window to close `board` as the board's own close button does (btnClose).
pub(super) fn request_close(app: &AppHandle, board: IndependentBoard) {
    if app.emit_to("main", INPUT_EVENT, serde_json::json!({ "board": board, "type": "close" })).is_err() {
        app.state::<State>().log.warn(lizzie_core::diagnostics::journal::Notice::WindowFailed);
    }
}

/// Whether a floating board's outer size can differ from its size. On Linux (GTK) the board is
/// undecorated and first shown so (`open_independent_board`): it has no frame, and tao's outer
/// size there is GDK's frame extents, which hold no measurement before GTK's first configure.
const BOARD_FRAMED: bool = cfg!(not(target_os = "linux"));

/// Puts the window's outer bounds at `p`, moved onto the work area it overlaps most and cut to it
/// where larger (`WindowPlacement::fit`): the boards and the main window draw their own title bars,
/// so bounds recorded on a screen since taken away would leave them where they cannot be seen or
/// moved. tao sizes the content, so a `framed` window's size is `p`'s less its frame.
fn set_outer(window: &WebviewWindow, p: WindowPlacement, framed: bool) -> Result<(), ApiError> {
    let fail = |e: tauri::Error| ApiError::new(ErrorKind::Unavailable, format!("placing a layout window failed: {e}"));
    if p.maximized { return window.maximize().map_err(fail); }
    window.unmaximize().map_err(fail)?;
    let p = p.fit(&super::work_areas(&window.available_monitors().unwrap_or_default()));
    let (mut width, mut height) = (p.width, p.height);
    if framed {
        let outer = window.outer_size().map_err(fail)?;
        let inner = window.inner_size().map_err(fail)?;
        width = width.saturating_sub(outer.width.saturating_sub(inner.width)).max(1);
        height = height.saturating_sub(outer.height.saturating_sub(inner.height)).max(1);
    }
    window.set_size(PhysicalSize::new(width, height)).map_err(fail)?;
    window.set_position(PhysicalPosition::new(p.x, p.y)).map_err(fail)
}

/// Java's independent board frames are undecorated, resizable and use screen-relative defaults.
#[tauri::command]
pub(super) async fn open_independent_board(app: AppHandle, state: tauri::State<'_, State>, board: IndependentBoard, title: String) -> Result<(), ApiError> {
    if let Some(window) = app.get_webview_window(label(board)) {
        window.set_title(&title).map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
        return Ok(());
    }
    let (saved, top) = {
        let wb = state.workbench.lock().unwrap();
        match board {
            IndependentBoard::Main => (wb.persisted().independent_main_board, wb.config().panels.independent_main_top),
            IndependentBoard::Sub => (wb.persisted().independent_sub_board, wb.config().panels.independent_sub_top),
        }
    };
    // GNOME Wayland reports no primary monitor: default to the main window's screen, then any screen.
    let monitor = match app.primary_monitor().map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))? {
        Some(monitor) => monitor,
        None => app.get_webview_window("main").and_then(|main| main.current_monitor().ok().flatten())
            .or_else(|| app.available_monitors().ok().and_then(|monitors| monitors.into_iter().next()))
            .ok_or_else(|| ApiError::new(ErrorKind::Unavailable, "no monitor is available for the floating board"))?,
    };
    let (screen_width, screen_height, scale) = (monitor.size().width, monitor.size().height, monitor.scale_factor());
    let size = if board == IndependentBoard::Main { 600.0 } else { 300.0 };
    let bounds = saved.unwrap_or(WindowPlacement {
        x: if board == IndependentBoard::Main { screen_width as i32 - (size * scale) as i32 } else { 0 },
        y: screen_height as i32 / 2 - (size * scale / 2.0) as i32,
        width: (size * scale) as u32, height: (size * scale) as u32, maximized: false,
    });
    // GTK: built shown, the board is mapped decorated before tao takes its decorations off, so
    // the desktop frames it first (Mutter on X11: a 37 px title bar whose height the board keeps or
    // loses; GNOME Wayland: GTK's own title bar and shadow) and it comes up at another size.
    // Built hidden, it is first shown undecorated, at its bounds.
    let window = super::window_frame::builder(&app, label(board), "board.html").map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?
        .grounded(&app)
        .webview_data(&app)
        .title(title).always_on_top(top).visible(cfg!(not(target_os = "linux")))
        .inner_size(f64::from(bounds.width) / scale, f64::from(bounds.height) / scale)
        .position(f64::from(bounds.x) / scale, f64::from(bounds.y) / scale)
        .disable_drag_drop_handler().build()
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, format!("opening the floating board failed: {e}")))?;
    let placed = set_outer(&window, bounds, BOARD_FRAMED);
    #[cfg(target_os = "linux")]
    window.show().map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
    placed
}

/// Closing from a panel flag records placement but does not invoke the native-close mode policy.
/// The window closes even when its bounds cannot be written (the error is still returned): the
/// workbench already shows it closed.
#[tauri::command]
pub(super) fn close_independent_board_window(app: AppHandle, state: tauri::State<'_, State>, board: IndependentBoard) -> Result<(), ApiError> {
    if let Some(window) = app.get_webview_window(label(board)) {
        let recorded = state.workbench.lock().unwrap().record_independent_board(board, placement(&window));
        window.destroy().map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
        recorded?;
    }
    Ok(())
}

/// Puts the windows where the current layout recorded them, when it is a custom layout with
/// 应用时恢复窗口位置 on: the main window and the floating boards it shows. The core has stored the
/// floating boards' bounds too, so a board that is not open yet opens there from the workbench
/// (with its title); an open one moves. The layout is applied and saved before this: a window the
/// system does not let move or resize (a Wayland compositor may refuse positioning) leaves it so,
/// and the main window says so in a notice naming the layout.
pub(super) fn restore(app: &AppHandle, shared: &Shared) {
    let layout = {
        let wb = shared.workbench.lock().unwrap();
        let layouts = &wb.config().layouts;
        layouts.custom_layout(layouts.current).filter(|c| c.restore_window).cloned()
    };
    let Some(layout) = layout else { return; };
    if place(app, &layout).is_err() {
        shared.log.warn(lizzie_core::diagnostics::journal::Notice::WindowFailed);
        let _ = app.emit_to("main", PLACEMENT_FAILED_EVENT, &layout.name);
    }
}

fn place(app: &AppHandle, layout: &CustomLayout) -> Result<(), ApiError> {
    #[cfg(feature = "acceptance")]
    if crate::acceptance::layout_place_fails() {
        return Err(ApiError::new(ErrorKind::Unavailable, "placing a layout window failed: injected placement fault"));
    }
    if let (Some(window), Some(bounds)) = (app.get_webview_window("main"), layout.window) { set_outer(&window, bounds, true)?; }
    for (board, shown, bounds) in [
        (IndependentBoard::Main, layout.definition.format == Format::FloatBoard, layout.float_main_window),
        (IndependentBoard::Sub, layout.definition.panels.float_sub_board, layout.float_sub_window),
    ] {
        if let (true, Some(window), Some(bounds)) = (shown, app.get_webview_window(label(board)), bounds) { set_outer(&window, bounds, BOARD_FRAMED)?; }
    }
    Ok(())
}
