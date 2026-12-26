use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::{Shell::*, WindowsAndMessaging::*}};

pub(super) fn install(view: &tauri::Webview) -> tauri::Result<()> {
    let target = view.clone();
    view.run_on_main_thread(move || {
        let Ok(hwnd) = target.window().hwnd() else { return };
        // SAFETY: use the direct Wry child on this window's UI thread only.
        unsafe {
            let Ok(child) = GetWindow(hwnd, GW_CHILD) else { return };
            let mut name = [0u16; 32];
            let n = GetClassNameW(child, &mut name);
            if !name[..n as usize].iter().copied().eq("WRY_WEBVIEW".encode_utf16()) { return; }
            if SetWindowSubclass(hwnd, Some(caption), 1, child.0 as usize).as_bool() { clip(hwnd, child); }
        }
    })
}

unsafe fn button(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe { let _ = GetClientRect(hwnd, &mut rect); }
    RECT { left: rect.right - 92, right: rect.right - 46, top: 0, bottom: 32 }
}

unsafe fn clip(hwnd: HWND, child: HWND) {
    unsafe {
        let mut r = RECT::default();
        if GetClientRect(hwnd, &mut r).is_err() { return; }
        let full = CreateRectRgnIndirect(&r);
        let hole = CreateRectRgnIndirect(&button(hwnd));
        CombineRgn(Some(full), Some(full), Some(hole), RGN_DIFF);
        let _ = DeleteObject(hole.into());
        if SetWindowRgn(child, Some(full), true) == 0 { let _ = DeleteObject(full.into()); }
        let _ = InvalidateRect(Some(hwnd), Some(&button(hwnd)), false);
    }
}

unsafe extern "system" fn caption(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, id: usize, data: usize) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY { let _ = RemoveWindowSubclass(hwnd, Some(caption), id); }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if msg == WM_SIZE { clip(hwnd, HWND(data as *mut _)); }
        if msg == WM_NCHITTEST {
            let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            if ScreenToClient(hwnd, &mut p).as_bool() && PtInRect(&button(hwnd), p).as_bool() { return LRESULT(HTMAXBUTTON as isize); }
        }
        if msg == WM_PAINT {
            let dc = GetDC(Some(hwnd));
            let r = button(hwnd);
            let bg = CreateSolidBrush(COLORREF(0xd1e2ea));
            let fg = CreateSolidBrush(COLORREF(0x3b3933));
            FillRect(dc, &r, bg);
            FrameRect(dc, &RECT{left:r.left+18,right:r.right-18,top:11,bottom:21}, fg);
            let _ = DeleteObject(bg.into()); let _ = DeleteObject(fg.into()); ReleaseDC(Some(hwnd),dc);
        }
        result
    }
}
