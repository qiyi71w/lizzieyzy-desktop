//! GTP 控制台 (Java `GtpConsolePane`, a non-modal JDialog owned by the main frame): a decorated,
//! resizable window of its own, so it can be moved off the main window and onto another screen.
//! It is built at its first opening and afterwards hidden and shown again; its close box hides it
//! and the text it shows stays. Its latest normal bounds (followed as it is moved and resized
//! while not maximized), whether it is maximized and whether it is shown are kept when it is
//! hidden and at exit, and a console shown at exit opens again at the next start. A first opening
//! places it inside the main window's bottom right corner, where the console used to open over
//! the workbench; saved bounds that no longer lie on a screen go there too, keeping their size.
use lizzie_core::api::{ApiError, ErrorKind};
use lizzie_core::settings::WindowPlacement;
use lizzie_core::workbench::Workbench;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use crate::appearance::Grounded;

use super::{Shared, State};

pub(super) const LABEL: &str = "gtp-console";
/// The console's close box hid it; the main window's menu check follows.
const CLOSED_EVENT: &str = "gtp-console-closed";
/// The content of a first opening (logical, at the main window's scale): the size the console
/// had over the workbench.
const DEFAULT_INNER: (f64, f64) = (760.0, 420.0);
/// The smallest content (logical): a few output lines and the whole command row in the longest
/// language at the default type size.
const MIN_INNER: (f64, f64) = (480.0, 160.0);
/// A first opening's distance from the main window's right and bottom edges (logical, at the
/// main window's scale), clear of the bottom bar.
const INSET: (f64, f64) = (12.0, 52.0);
/// How much of saved bounds must lie on a screen (logical, at the main window's scale) for the
/// console to open there.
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
    #[cfg(target_os = "macos")]
    if let Some(main) = app.get_webview_window("main") {
        reattach(&main, &window);
    }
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

/// macOS: AppKit takes a child window off its parent when it is ordered out (the console hidden:
/// tao's `set_visible(false)` sends `orderOut:`), and ordering it in again
/// (`makeKeyAndOrderFront:`) does not put it back, so the console shown again would no longer move
/// and minimize with the main window. It is made the main window's child again, as `build` made
/// it. On the main thread, after the show queued before it.
#[cfg(target_os = "macos")]
fn reattach(main: &WebviewWindow, console: &WebviewWindow) {
    use objc2_app_kit::{NSWindow, NSWindowOrderingMode};
    let (parent, child) = (main.clone(), console.clone());
    let _ = main.run_on_main_thread(move || {
        let (Ok(parent), Ok(child)) = (parent.ns_window(), child.ns_window()) else { return };
        // SAFETY: on the main thread; both are the live NSWindows of open windows.
        let (parent, child) = unsafe { (&*parent.cast::<NSWindow>(), &*child.cast::<NSWindow>()) };
        if child.parentWindow().is_none() {
            unsafe { parent.addChildWindow_ordered(child, NSWindowOrderingMode::Above) };
        }
    });
}

/// Owned by the main window, at the bounds it last had while enough of them lies on a screen;
/// otherwise inside the main window's bottom right corner, on the main window's screen, at the
/// saved size where that screen's work area has room for it. Maximized when it was.
fn build(app: &AppHandle, shared: &Shared, title: String) -> Result<(), ApiError> {
    let (saved, main_saved) = {
        let wb = shared.workbench.lock().unwrap();
        (wb.persisted().gtp_console, wb.persisted().window)
    };
    let main = app.get_webview_window("main");
    // The corner's sizes are logical at the scale of the main window's screen, where it goes.
    let main_scale = main.as_ref().and_then(|m| m.scale_factor().ok()).unwrap_or(1.0);
    let px = |v: f64| (v * main_scale).round() as i32;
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
            let size = saved.map_or([px(DEFAULT_INNER.0) as u32, px(DEFAULT_INNER.1) as u32], |p| [p.width, p.height]);
            let corner = WindowPlacement::main_corner(bounds, area, size, [px(INSET.0), px(INSET.1)]);
            Some(WindowPlacement { maximized: saved.is_some_and(|p| p.maximized), ..corner })
        });
    // The bounds are physical pixels. The builder takes logical ones: convert at the scale of the
    // screen the saved position is on, as the main window's own bounds are (`restored_config`).
    // On Windows that is only where the window is created; it is placed in physical pixels below.
    let scale = placement
        .and_then(|p| app.monitor_from_point(f64::from(p.x), f64::from(p.y)).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
        .map_or(main_scale, |m| m.scale_factor());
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
    if let Some(p) = placement {
        // Windows (tao): the builder's logical position goes to the first screen it falls on at
        // that screen's own scale, which on screens with different scaling can be another one
        // than the bounds were saved on, and the created frame is measured at the system scale.
        // The move comes first: a move onto a screen with another scale ends with tao's DPI change
        // (the content keeps its logical size, at the size Windows suggests on Windows 11), so the
        // saved content size is set once the window has that screen's scale and keeps it, and the
        // position again after that, as the DPI change may shift the window.
        #[cfg(target_os = "windows")]
        {
            let _ = window.set_position(tauri::PhysicalPosition::new(p.x, p.y));
            let _ = window.set_size(tauri::PhysicalSize::new(p.width, p.height));
            let _ = window.set_position(tauri::PhysicalPosition::new(p.x, p.y));
        }
        // Its normal bounds until it is moved or resized, also when it opens maximized.
        shared.workbench.lock().unwrap().track_gtp_console(p);
        if p.maximized {
            let _ = window.maximize();
        }
    }
    let _ = window.set_focus();
    Ok(())
}

/// The console moved or was resized: while shown and neither maximized nor minimized, these are
/// its latest normal bounds. On Linux the size kept is the page's (`window_placement`), which
/// follows the window a moment later: the bounds are read again once it has.
pub(super) fn tracked(app: &AppHandle) {
    track_now(app);
    #[cfg(target_os = "linux")]
    {
        let app = app.clone();
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || track_now(&app));
    }
}

fn track_now(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let normal = window.is_visible().unwrap_or(false) && is_normal(&window);
    if let Some(p) = normal.then(|| super::window_placement(&window, None)).flatten() {
        app.state::<State>().workbench.lock().unwrap().track_gtp_console(p);
    }
}

/// Neither maximized nor minimized. Windows reads the window's own state: tao reports a maximize
/// only at the `WM_SIZE` that follows the move it reports first, so on that move the runtime still
/// calls the maximized console normal. Windows sets the state before it moves the window, for a
/// maximize, a restore and a minimize alike, so every move and size change sees the state it ends in.
#[cfg(target_os = "windows")]
fn is_normal(window: &WebviewWindow) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsZoomed};
    // SAFETY: `hwnd` is this live window's handle; the calls only read its state.
    window.hwnd().is_ok_and(|hwnd| unsafe { !IsZoomed(hwnd).as_bool() && !IsIconic(hwnd).as_bool() })
}

#[cfg(not(target_os = "windows"))]
fn is_normal(window: &WebviewWindow) -> bool {
    !window.is_maximized().unwrap_or(true) && !window.is_minimized().unwrap_or(true)
}

/// Records the shown console's bounds and whether it is maximized, and whether it stays shown.
fn record(shared: &Shared, wb: &mut Workbench, window: &WebviewWindow, open: bool) {
    let maximized = window.is_maximized().unwrap_or(false);
    if !maximized {
        if let Some(p) = super::window_placement(window, None) {
            wb.track_gtp_console(p);
        }
    }
    if let Err(error) = wb.record_gtp_console(Some(maximized), open) {
        shared.log.warn(&error.message);
    }
}

/// Hides the console, keeping its bounds for the next opening and the next start.
fn hide(shared: &Shared, window: &WebviewWindow) {
    record(shared, &mut shared.workbench.lock().unwrap(), window, false);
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
    if window.is_visible().unwrap_or(false) {
        record(shared, wb, &window, true);
    } else if let Err(error) = wb.record_gtp_console(None, false) {
        shared.log.warn(&error.message);
    }
}
