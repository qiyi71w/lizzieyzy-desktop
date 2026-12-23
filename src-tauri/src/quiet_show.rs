//! Windows: a window without a system frame, built hidden, shown without a flash and, when it comes
//! back with the application, without being activated, also maximized.
//!
//! A hidden window takes its maximized size only as it shows, and its page draws for that size
//! after it: the window is shown cloaked (composed, but not on the screen) and uncloaked once its
//! page has drawn.
//!
//! The runtime's `show` activates the window, and giving the focus back afterwards does not hold:
//! the web view takes the keyboard for its window a moment later. `ShowWindow` has no way to show a
//! window maximized but inactive, so its activation is refused while it shows; the user activates
//! it as any other afterwards.
use std::cell::Cell;
use tauri::WebviewWindow;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowPos, SetWindowsHookExW, UnhookWindowsHookEx, HCBT_ACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WH_CBT,
};

thread_local! {
    /// The window being shown, whose activation is refused.
    static SHOWING: Cell<usize> = const { Cell::new(0) };
}

unsafe extern "system" fn refuse_activation(code: i32, window: WPARAM, detail: LPARAM) -> LRESULT {
    if code == HCBT_ACTIVATE as i32 && window.0 == SHOWING.get() {
        return LRESULT(1);
    }
    // SAFETY: the arguments are this hook call's own.
    unsafe { CallNextHookEx(None, code, window, detail) }
}

/// Readies the still hidden `window`: cloaked until [`reveal`], moved to `x`, `y` (physical pixels)
/// and its frame measured anew, as until then its content is measured under the title bar it does
/// not have. Moved twice, as a move onto a screen with another scale can shift it.
pub(super) fn place(window: &WebviewWindow, x: i32, y: i32) -> tauri::Result<()> {
    let hwnd = window.hwnd()?;
    cloak(hwnd, true)?;
    for _ in 0..2 {
        // SAFETY: `hwnd` is this live window's handle; the call only moves it.
        unsafe { SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) }.map_err(failed)?;
    }
    Ok(())
}

/// Puts the shown `window` on the screen.
pub(super) fn reveal(window: &WebviewWindow) -> tauri::Result<()> {
    cloak(window.hwnd()?, false)
}

fn cloak(hwnd: HWND, on: bool) -> tauri::Result<()> {
    let on = i32::from(on);
    // SAFETY: the attribute takes a BOOL, which `on` is, and it outlives the call.
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, std::ptr::from_ref(&on).cast(), size_of::<i32>() as u32) }.map_err(failed)
}

fn failed(e: windows::core::Error) -> tauri::Error {
    tauri::Error::Io(std::io::Error::other(e))
}

/// Shows `window` right behind `main`, which keeps the keyboard or, still hidden, takes it once it
/// shows; a window kept on top stays above. On the thread that owns both.
pub(super) fn behind(window: &WebviewWindow, main: &WebviewWindow) -> tauri::Result<()> {
    let (hwnd, front) = (window.hwnd()?, main.hwnd()?);
    SHOWING.set(hwnd.0 as usize);
    // SAFETY: the hook is this thread's only and is removed below, before the thread goes on.
    let hook = unsafe { SetWindowsHookExW(WH_CBT, Some(refuse_activation), None, GetCurrentThreadId()) };
    let shown = window.show();
    if let Ok(hook) = hook {
        // SAFETY: `hook` was set above and is removed once.
        let _ = unsafe { UnhookWindowsHookEx(hook) };
    }
    shown?;
    if !window.is_always_on_top()? {
        // SAFETY: both are live windows' handles; the call only reorders `hwnd`.
        let _ = unsafe { SetWindowPos(hwnd, Some(front), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }
    // While both web views start, `main`'s can miss the keyboard its window was given.
    if main.is_visible()? {
        AsRef::<tauri::Webview>::as_ref(main).set_focus()?;
    }
    Ok(())
}
