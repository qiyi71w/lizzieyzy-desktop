//! The normal (neither maximized nor minimized) bounds of a tool window that opens maximized again
//! when it was closed so (Java `noneMax`): the 弈客 web window and 超级鹰眼. A maximized window does
//! not show them, so each move and size change is followed while the window is normal. In physical
//! pixels: the outer position and the content's size.
use lizzie_core::settings::WindowPlacement;
use tauri::Window;
#[cfg(target_os = "linux")]
use tauri::Manager;

/// Linux: each window's bounds as every move or resize since its last [`settled`] left them, while
/// the window still called itself normal.
#[cfg(target_os = "linux")]
#[derive(Default)]
pub(super) struct SeenBounds(std::sync::Mutex<std::collections::HashMap<String, Vec<WindowPlacement>>>);

/// The window moved or was resized (its window events, on the main thread): `keep` takes its latest
/// normal bounds. On Linux the window manager's maximized state can follow the size change, so the
/// bounds are settled a moment later, once it has; the bounds of this event are kept meanwhile, as
/// the window can be maximized within that moment. The timer is the main thread's: set from an async
/// command's thread, it left the window's later bar drags stopping short under X11.
pub(super) fn tracked(window: &Window, keep: fn(&Window, WindowPlacement)) {
    #[cfg(not(target_os = "linux"))]
    if let Some(normal) = settled(window) {
        keep(window, normal);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(seen) = shown_normal(window) {
            window.state::<SeenBounds>().0.lock().unwrap().entry(window.label().to_string()).or_default().push(seen);
        }
        let window = window.clone();
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
            if let Some(normal) = settled(&window) {
                keep(&window, normal);
            }
        });
    }
}

/// The window's latest normal bounds as far as it tells them now. On Linux, a window that is no
/// longer normal gives the latest bounds seen since the last settling, except the bounds it now
/// shows maximized: those are the maximize's own size change, seen before the window manager's
/// maximized state.
pub(super) fn settled(window: &Window) -> Option<WindowPlacement> {
    #[cfg(target_os = "linux")]
    {
        let seen = window.state::<SeenBounds>().0.lock().unwrap().remove(window.label()).unwrap_or_default();
        if !is_normal(window) {
            let maximized = window.is_maximized().unwrap_or(false).then(|| bounds(window)).flatten();
            return seen.into_iter().rev().find(|p| Some(*p) != maximized);
        }
    }
    shown_normal(window)
}

/// The window's bounds while it is shown and normal.
fn shown_normal(window: &Window) -> Option<WindowPlacement> {
    (window.is_visible().unwrap_or(false) && is_normal(window)).then(|| bounds(window)).flatten()
}

fn bounds(window: &Window) -> Option<WindowPlacement> {
    let (pos, size) = (window.outer_position().ok()?, window.inner_size().ok()?);
    Some(WindowPlacement { x: pos.x, y: pos.y, width: size.width, height: size.height, maximized: false })
}

/// Neither maximized nor minimized. Windows reads the window's own state: tao reports a maximize
/// only at the `WM_SIZE` that follows the move it reports first (as for GTP 控制台).
#[cfg(target_os = "windows")]
fn is_normal(window: &Window) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsZoomed};
    // SAFETY: `hwnd` is this live window's handle; the calls only read its state.
    window.hwnd().is_ok_and(|hwnd| unsafe { !IsZoomed(hwnd).as_bool() && !IsIconic(hwnd).as_bool() })
}

#[cfg(not(target_os = "windows"))]
fn is_normal(window: &Window) -> bool {
    !window.is_maximized().unwrap_or(true) && !window.is_minimized().unwrap_or(true)
}
