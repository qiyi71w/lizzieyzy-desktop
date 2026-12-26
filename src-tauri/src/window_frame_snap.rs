//! Only the resizable tools migrated from system captions use this hit target.
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{HiDpi::GetDpiForWindow, Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{GetClientRect, HTCLIENT, HTMAXBUTTON, WM_NCDESTROY, WM_NCHITTEST}},
};

pub(super) fn install(window: &tauri::WebviewWindow) -> tauri::Result<()> {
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
        if let Ok(hwnd) = target.hwnd() {
            // SAFETY: this is the window's owning thread. No borrowed data is retained.
            unsafe { let _ = SetWindowSubclass(hwnd, Some(caption), 1, compact as usize); }
        }
    })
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
        if message != WM_NCHITTEST || result.0 != HTCLIENT as isize { return result; }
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
            return LRESULT(HTMAXBUTTON as isize);
        }
        result
    }
}
