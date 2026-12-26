//! Only the resizable tools migrated from system captions use this hit target.
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{HiDpi::GetDpiForWindow, Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{EnumChildWindows, GetAncestor, GA_ROOT, GetClientRect, GetWindowThreadProcessId, HTCLIENT,
            HTMAXBUTTON, HTTRANSPARENT, WM_NCDESTROY, WM_NCHITTEST, WM_PARENTNOTIFY, WM_CREATE}},
};

pub(super) fn install(window: &tauri::Webview) -> tauri::Result<()> {
    use windows::core::Interface;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings9;
    window.with_webview(|platform| {
        // SAFETY: use this local webview's controller only on its owning thread.
        unsafe {
            let settings = platform.controller().CoreWebView2()
                .and_then(|core| core.Settings())
                .and_then(|settings| settings.cast::<ICoreWebView2Settings9>());
            if let Ok(settings) = settings {
                let _ = settings.SetIsNonClientRegionSupportEnabled(true);
            }
        }
    })?;
    let compact = matches!(window.label(), crate::big_winrate::LABEL | crate::control_panel::LABEL);
    let target = window.clone();
    window.run_on_main_thread(move || {
        if let Ok(hwnd) = target.window().hwnd() {
            // SAFETY: this is the window's owning thread. No borrowed data is retained.
            unsafe {
                let _ = SetWindowSubclass(hwnd, Some(caption), 1, compact as usize);
                let _ = EnumChildWindows(Some(hwnd), Some(child), LPARAM(compact as isize));
            }
        }
    })
}

unsafe extern "system" fn child(hwnd: HWND, compact: LPARAM) -> windows::core::BOOL {
    // SAFETY: only attach to children of the local tool on this UI thread.
    unsafe {
        if GetWindowThreadProcessId(hwnd, None) == windows::Win32::System::Threading::GetCurrentThreadId() {
            let _ = SetWindowSubclass(hwnd, Some(caption), 2, compact.0 as usize);
        }
    }
    true.into()
}

unsafe extern "system" fn caption(
    hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, id: usize, compact: usize,
) -> LRESULT {
    // SAFETY: all handles and parameters are for this active window message.
    unsafe {
        if message == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(caption), id);
        }
        let result = DefSubclassProc(hwnd, message, w, l);
        if message == WM_PARENTNOTIFY && w.0 as u16 == WM_CREATE as u16 {
            child(HWND(l.0 as *mut _), LPARAM(compact as isize));
        }
        if message != WM_NCHITTEST || (id == 1 && result.0 != HTCLIENT as isize) { return result; }
        // The WebView's nonclient island can be only as wide as the button.
        // All geometry is relative to the top-level tool, not the child.
        let hwnd = GetAncestor(hwnd, GA_ROOT);
        // Preserve tao's resize edges. Use signed screen coordinates on secondary displays.
        let mut point = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
        let mut rect = RECT::default();
        if !ScreenToClient(hwnd, &mut point).as_bool() || GetClientRect(hwnd, &mut rect).is_err() {
            return result;
        }
        let scale = f64::from(GetDpiForWindow(hwnd)) / 96.0;
        // windowBar.css: three trailing buttons. compactTool.css reserves 48px for dragging.
        let width = if compact != 0 { ((f64::from(rect.right) / scale - 48.0) / 3.0).clamp(24.0, 46.0) } else { 46.0 };
        let right = f64::from(rect.right - point.x) / scale;
        if point.y >= 0 && f64::from(point.y) < 32.0 * scale && right > width && right <= width * 2.0 {
            return LRESULT(if id == 2 { HTTRANSPARENT as isize } else { HTMAXBUTTON as isize });
        }
        result
    }
}
