//! Windows 11 needs a real nonclient hit on the top-level tool to expose Snap Layouts.
//! Leave the accessible button in the DOM, but clip its rectangle out of the local Wry
//! container so that the top-level HWND draws it and receives its pointer messages.
use std::{cell::RefCell, collections::HashMap};
use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::{HiDpi::GetDpiForWindow,
    Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}};

#[derive(Clone, Copy)]
struct Caption { colors: [u32; 4], hover: bool, pressed: bool, compact: bool, console: bool }
thread_local! {
    static BUTTONS: RefCell<HashMap<isize, Caption>> = RefCell::new(HashMap::new());
    static LISTS: RefCell<HashMap<isize, tauri::Webview>> = RefCell::new(HashMap::new());
}

pub(super) fn install(view: &tauri::Webview, colors: [u32; 4]) -> tauri::Result<()> {
    let target = view.clone();
    let compact = matches!(view.label(), crate::big_winrate::LABEL | crate::control_panel::LABEL
        | crate::SUGGESTIONS_WINDOW | crate::SUGGESTIONS_SUB_WINDOW);
    let console = view.label() == crate::gtp_console::LABEL;
    view.run_on_main_thread(move || {
        let Ok(hwnd) = target.window().hwnd() else { return };
        // SAFETY: the tool and its direct Wry child are live on this UI thread.
        unsafe {
            if !SetWindowSubclass(hwnd, Some(caption), 1, 0).as_bool() { return; }
            BUTTONS.with_borrow_mut(|map| {
                map.entry(hwnd.0 as isize).or_insert(Caption { colors, hover: false, pressed: false, compact, console }).colors = colors;
            });
            if matches!(target.label(), crate::SUGGESTIONS_WINDOW | crate::SUGGESTIONS_SUB_WINDOW) {
                LISTS.with_borrow_mut(|map| map.insert(hwnd.0 as isize, target));
            }
            clip(hwnd);
        }
    })
}

unsafe fn button(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe { let _ = GetClientRect(hwnd, &mut rect); }
    let scale = unsafe { GetDpiForWindow(hwnd) } as f64 / 96.0;
    let state = BUTTONS.with_borrow(|map| map.get(&(hwnd.0 as isize)).copied());
    // Mirror compactTool.css and the console's one-pixel bottom divider.
    let width = if state.is_some_and(|s| s.compact) {
        ((f64::from(rect.right) / scale - 48.0) / 3.0).clamp(24.0, 46.0)
    } else { 46.0 };
    let height = if state.is_some_and(|s| s.console) { 31.0 } else { 32.0 };
    RECT {
        left: rect.right - (2.0 * width * scale).round() as i32,
        right: rect.right - (width * scale).round() as i32,
        top: 0,
        bottom: (height * scale).round() as i32,
    }
}

unsafe fn clip(hwnd: HWND) {
    unsafe {
        let Ok(child) = GetWindow(hwnd, GW_CHILD) else { return };
        let mut name = [0u16; 32];
        let n = GetClassNameW(child, &mut name);
        if !name[..n as usize].iter().copied().eq("WRY_WEBVIEW".encode_utf16()) { return; }
        let mut r = RECT::default();
        if GetClientRect(hwnd, &mut r).is_err() || r.right == 0 { return; }
        let full = CreateRectRgnIndirect(&r);
        let hole = CreateRectRgnIndirect(&button(hwnd));
        let combined = CombineRgn(Some(full), Some(full), Some(hole), RGN_DIFF);
        let _ = DeleteObject(hole.into());
        // Windows owns the resulting region only after a successful transfer.
        if combined.0 == 0 || SetWindowRgn(child, Some(full), true) == 0 { let _ = DeleteObject(full.into()); }
        let _ = InvalidateRect(Some(hwnd), Some(&button(hwnd)), false);
    }
}

unsafe fn paint(hwnd: HWND, state: Caption) {
    unsafe {
        let dc = GetDC(Some(hwnd));
        let r = button(hwnd);
        let hover = usize::from(state.hover);
        let bg = CreateSolidBrush(COLORREF(state.colors[hover]));
        let fg = CreateSolidBrush(COLORREF(state.colors[hover + 2]));
        FillRect(dc, &r, bg);
        let x = (r.left + r.right) / 2;
        let y = r.bottom / 2;
        let d = (y * 5 + 8) / 16;
        let mut icon = RECT { left: x - d, right: x + d, top: y - d, bottom: y + d };
        if IsZoomed(hwnd).as_bool() {
            let offset = (d * 2 + 2) / 5;
            icon.left += offset;
            icon.bottom -= offset;
            FrameRect(dc, &icon, fg);
            icon.left -= offset;
            icon.right -= offset;
            icon.top += offset;
            icon.bottom += offset;
            FillRect(dc, &icon, bg);
        }
        FrameRect(dc, &icon, fg);
        let _ = DeleteObject(bg.into());
        let _ = DeleteObject(fg.into());
        ReleaseDC(Some(hwnd), dc);
    }
}

unsafe extern "system" fn caption(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    // SAFETY: called on this tool's UI thread. Never borrow the map across a Win32 call:
    // capture changes, sizing and destruction can send nested messages.
    unsafe {
        let key = hwnd.0 as isize;
        if msg == WM_NCDESTROY {
            BUTTONS.with_borrow_mut(|map| map.remove(&key));
            LISTS.with_borrow_mut(|map| map.remove(&key));
            let _ = RemoveWindowSubclass(hwnd, Some(caption), id);
            return DefSubclassProc(hwnd, msg, w, l);
        }
        let hit = w.0 == HTMAXBUTTON as usize;
        if msg == WM_NCLBUTTONDOWN && hit {
            BUTTONS.with_borrow_mut(|map| { if let Some(s) = map.get_mut(&key) { s.pressed = true; } });
            let _ = SetCapture(hwnd);
            return LRESULT(0);
        }
        if msg == WM_LBUTTONUP && BUTTONS.with_borrow(|map| map.get(&key).is_some_and(|s| s.pressed)) {
            let _ = ReleaseCapture();
            let p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            if PtInRect(&button(hwnd), p).as_bool() {
                // The native hit bypasses the list's DOM button. Restore its normal click
                // focus so Space activates the button instead of the list shortcut.
                if let Some(list) = LISTS.with_borrow(|map| map.get(&key).cloned()) {
                    let _ = list.eval("document.querySelector('button.maximize')?.focus({preventScroll:true})");
                }
                let command = if IsZoomed(hwnd).as_bool() { SC_RESTORE } else { SC_MAXIMIZE };
                let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0));
            }
            return LRESULT(0);
        }
        if msg == WM_CAPTURECHANGED {
            BUTTONS.with_borrow_mut(|map| { if let Some(s) = map.get_mut(&key) { s.pressed = false; } });
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if msg == WM_SIZE { clip(hwnd); }
        if msg == WM_NCHITTEST && result.0 == HTCLIENT as isize {
            let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            if ScreenToClient(hwnd, &mut p).as_bool() && PtInRect(&button(hwnd), p).as_bool() { return LRESULT(HTMAXBUTTON as isize); }
        }
        if msg == WM_NCMOUSEMOVE || msg == WM_NCMOUSELEAVE {
            let hover = msg == WM_NCMOUSEMOVE && hit;
            let changed = BUTTONS.with_borrow_mut(|map| map.get_mut(&key).is_some_and(|s| std::mem::replace(&mut s.hover, hover) != hover));
            if changed {
                if hover {
                    let mut track = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_NONCLIENT | TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut track);
                }
                let _ = InvalidateRect(Some(hwnd), Some(&button(hwnd)), false);
            }
        }
        if msg == WM_PAINT {
            if let Some(state) = BUTTONS.with_borrow(|map| map.get(&key).copied()) { paint(hwnd, state); }
        }
        result
    }
}
