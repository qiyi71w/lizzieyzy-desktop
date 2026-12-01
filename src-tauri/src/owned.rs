//! Windows the main window owns (built with `.parent(main)`, as Java's JDialogs owned by the main
//! frame) whose close box only hides them, so they are shown again later: 独立棋局控制面板 and the
//! GTP 控制台. Every such window is shown again through `show`.
use tauri::WebviewWindow;

/// Shows the hidden owned window again. macOS: AppKit takes a child window off its parent when it
/// is ordered out (tao's `set_visible(false)` sends `orderOut:`), and ordering it in again
/// (`makeKeyAndOrderFront:`) does not put it back, so the window shown again would no longer move
/// and minimize with the main window. It is made the main window's child again, as building it
/// made it. Elsewhere the owner relation outlives the hide.
pub(super) fn show(window: &WebviewWindow) -> tauri::Result<()> {
    window.show()?;
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;
        if let Some(main) = window.app_handle().get_webview_window("main") {
            reattach(&main, window);
        }
    }
    Ok(())
}

/// On the main thread, after the show queued before it.
#[cfg(target_os = "macos")]
fn reattach(main: &WebviewWindow, owned: &WebviewWindow) {
    use objc2_app_kit::{NSWindow, NSWindowOrderingMode};
    let (parent, child) = (main.clone(), owned.clone());
    let _ = main.run_on_main_thread(move || {
        let (Ok(parent), Ok(child)) = (parent.ns_window(), child.ns_window()) else { return };
        // SAFETY: on the main thread; both are the live NSWindows of open windows.
        let (parent, child) = unsafe { (&*parent.cast::<NSWindow>(), &*child.cast::<NSWindow>()) };
        if child.parentWindow().is_none() {
            unsafe { parent.addChildWindow_ordered(child, NSWindowOrderingMode::Above) };
        }
    });
}
