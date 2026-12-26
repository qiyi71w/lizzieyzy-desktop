//! Only the resizable tools migrated from system captions use this hit target.
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{HiDpi::GetDpiForWindow, Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{GetClientRect, GetWindow, GW_CHILD, HTCLIENT, HTMAXBUTTON, HTTRANSPARENT, WM_NCDESTROY, WM_NCHITTEST}},
};

pub(super) fn install(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let compact = matches!(window.label(), crate::big_winrate::LABEL | crate::control_panel::LABEL);
    let target = window.clone();
    window.run_on_main_thread(move || {
        if let Ok(hwnd) = target.hwnd() {
            // SAFETY: this is the window's owning thread. No borrowed data is retained.
            unsafe {
                let _ = SetWindowSubclass(hwnd, Some(caption), 1, compact as usize);
                // Let the parent receive nonclient moves over the maximize button
                // instead of the full-client Wry container consuming them.
                if let Ok(child) = GetWindow(hwnd, GW_CHILD) {
                    let _ = SetWindowSubclass(child, Some(caption), 2, compact as usize);
                }
            }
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
            return LRESULT(if id == 2 { HTTRANSPARENT as isize } else { HTMAXBUTTON as isize });
        }
        result
    }
}
