//! 抓取死活题 (Java `LizzieFrame.startCaptureTsumeGo` and its helper process). Each display is
//! captured once and covered by a borderless overlay that shows its picture, frozen, under the
//! calibration layer of the problem pictures (`ui/src/tsumego/calibration`), so the problem can
//! be marked on whichever display shows it. 抓取前隐藏主窗口 hides the main window first; the
//! capture then waits only until the window has left the screen, at most [`HIDE_LIMIT`].
//! Finishing the calibration on any overlay reports the problem to the main window, which enters
//! it into 死活分析.
//! Finishing, Escape or closing any overlay ends the whole capture: every overlay goes and the
//! main window comes back with the focus. The solver tool window stays out of the picture and
//! returns only if it is still wanted when the capture ends.
//!
//! A Wayland desktop lets no program read the screen or place a window on a given display: there
//! the desktop portal's one picture of the whole desktop is calibrated in one overlay, fitted to it
//! as an imported picture is.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use lizzie_core::api::{ApiError, ErrorKind};
use lizzie_core::settings::{CaptureSettings, Language};
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::tsumego::image::DecodedImage;
use lizzie_core::tsumego::recognize::{detect_grid, CalibrationGrid, DetectedGrid};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::appearance::Grounded;
use crate::screen::{self, Display, Pictures};
use crate::storage::WebviewData;
use crate::tsumego_image::{picture_response, read_problem, read_stones};
use crate::State;
use crate::tsumego_tool;

/// The overlays' window labels: this, then the capture's number and the overlay's place among
/// its overlays.
pub(crate) const WINDOW_PREFIX: &str = "tsumego-capture-";
/// The finished capture, to the main window. Payload: [`CaptureDone`].
pub const DONE_EVENT: &str = "tsumego-capture-done";

/// How often, and for how long at most, the capture checks whether the hidden main window has
/// left the screen.
const HIDE_POLL: Duration = Duration::from_millis(10);
const HIDE_LIMIT: Duration = Duration::from_secs(2);
/// On a Wayland desktop nothing tells when the hidden window has gone: the compositor animates it
/// away (GNOME shrinks and fades it for 150 ms), and the portal's picture would catch it. This
/// long after the hide it has.
#[cfg(target_os = "linux")]
const PORTAL_HIDE: Duration = Duration::from_millis(300);

fn unavailable(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorKind::Unavailable, message)
}

/// One overlay: its picture and the grid found in it, and the display it covers. Without a
/// display (a Wayland desktop) the picture is the whole desktop's, fitted to the overlay; with one
/// it is that display's, shown frozen at its own size.
struct Overlay {
    label: String,
    picture: Arc<DecodedImage>,
    detected: Option<DetectedGrid>,
    display: Option<Display>,
}

/// The capture from its start to its end, and how many captures have begun: the running one's
/// number is in its overlays' labels, so a window or a call left from an earlier capture never acts
/// on a later one.
#[derive(Default)]
struct Session {
    begun: u64,
    stage: Stage,
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    /// Hiding the main window and taking the pictures.
    Starting {
        main_hidden: bool,
    },
    Open {
        overlays: Vec<Overlay>,
        main_hidden: bool,
    },
}

/// What ending a capture undoes: the overlays to close, and whether the main window was hidden.
#[derive(Debug, PartialEq)]
struct Ended {
    capture: u64,
    overlays: Vec<String>,
    main_hidden: bool,
}

/// The label of overlay `place` of capture `capture`.
fn overlay_label(capture: u64, place: usize) -> String {
    format!("{WINDOW_PREFIX}{capture}-{place}")
}

impl Session {
    /// Starts a capture unless one is running; its number.
    fn begin(&mut self) -> Option<u64> {
        if !matches!(self.stage, Stage::Idle) {
            return None;
        }
        self.begun += 1;
        self.stage = Stage::Starting { main_hidden: false };
        Some(self.begun)
    }

    /// The main window is being hidden: the end shows it again.
    fn hid_main(&mut self) {
        if let Stage::Starting { main_hidden } = &mut self.stage {
            *main_hidden = true;
        }
    }

    /// The pictures of capture `capture` are taken: `overlays` show them. False when that capture
    /// is no longer the one starting.
    fn open(&mut self, capture: u64, overlays: Vec<Overlay>) -> bool {
        match self.stage {
            Stage::Starting { main_hidden } if self.begun == capture => {
                self.stage = Stage::Open { overlays, main_hidden };
                true
            }
            _ => false,
        }
    }

    /// The running capture's overlay labelled `label`.
    fn overlay(&self, label: &str) -> Option<&Overlay> {
        match &self.stage {
            Stage::Open { overlays, .. } => overlays.iter().find(|o| o.label == label),
            _ => None,
        }
    }

    /// The overlay to give the focus: the one on the display under the pointer (`pointer` in
    /// physical pixels), else the first.
    fn overlay_at(&self, pointer: Option<(f64, f64)>) -> Option<&str> {
        let Stage::Open { overlays, .. } = &self.stage else {
            return None;
        };
        let under = |o: &&Overlay| pointer.is_some_and(|(x, y)| o.display.is_some_and(|d| d.contains(x, y)));
        overlays
            .iter()
            .find(under)
            .or(overlays.first())
            .map(|o| o.label.as_str())
    }

    /// Ends capture `capture` at whatever stage it reached; `None` when it is not the one running.
    fn end(&mut self, capture: u64) -> Option<Ended> {
        if self.begun != capture {
            return None;
        }
        match std::mem::take(&mut self.stage) {
            Stage::Idle => None,
            Stage::Starting { main_hidden } => Some(Ended {
                capture,
                overlays: Vec::new(),
                main_hidden,
            }),
            Stage::Open { overlays, main_hidden } => Some(Ended {
                capture,
                overlays: overlays.into_iter().map(|o| o.label).collect(),
                main_hidden,
            }),
        }
    }

    /// Ends the running capture when `overlay` is one of its overlays; `None` otherwise (no
    /// capture runs, or the window is left from an earlier one).
    fn end_from(&mut self, overlay: &str) -> Option<Ended> {
        self.overlay(overlay)?;
        self.end(self.begun)
    }
}

/// The capture in progress.
#[derive(Default)]
pub struct Capture(Mutex<Session>);

/// Polls `gone` every [`HIDE_POLL`] until it holds, for at most [`HIDE_LIMIT`], `sleep` doing the
/// waiting; returns whether it held. A window already gone costs no wait.
fn wait_until(mut gone: impl FnMut() -> bool, mut sleep: impl FnMut(Duration)) -> bool {
    let mut waited = Duration::ZERO;
    while !gone() {
        if waited >= HIDE_LIMIT {
            return false;
        }
        sleep(HIDE_POLL);
        waited += HIDE_POLL;
    }
    true
}

/// Hides a window and returns once it has left the screen: the window system no longer
/// shows it (on X11 the server has unmapped it, on macOS the window server no longer lists it on
/// screen, on Windows the desktop has been composed without it, with the hiding animation off, on
/// Wayland the compositor's animation has had [`PORTAL_HIDE`]).
/// After [`HIDE_LIMIT`] it returns anyway and the capture goes ahead, the window possibly still in
/// the picture.
fn hide_window(window: &WebviewWindow) {
    #[cfg(windows)]
    set_transitions(window, false);
    let _ = window.hide();
    let mut off_screen = off_screen_check(window);
    wait_until(
        || window.is_visible().is_ok_and(|shown| !shown) && off_screen(),
        std::thread::sleep,
    );
    // SAFETY: no arguments; it returns once the desktop has been composed again.
    #[cfg(windows)]
    let _ = unsafe { windows::Win32::Graphics::Dwm::DwmFlush() };
}

fn show_main(main: &WebviewWindow) {
    let _ = main.show();
    #[cfg(windows)]
    set_transitions(main, true);
}

/// Windows animates a window that hides; the capture would catch it fading.
#[cfg(windows)]
fn set_transitions(main: &WebviewWindow, on: bool) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
    let Ok(hwnd) = main.hwnd() else { return };
    let disabled = i32::from(!on);
    // SAFETY: the attribute takes a BOOL, which `disabled` is, and it outlives the call.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            std::ptr::from_ref(&disabled).cast(),
            size_of::<i32>() as u32,
        )
    };
}

/// On X11: whether the server has unmapped the main window, which the hide only asks for. Where the
/// desktop portal takes the picture: whether [`PORTAL_HIDE`] has passed.
#[cfg(target_os = "linux")]
fn off_screen_check(main: &WebviewWindow) -> Box<dyn FnMut() -> bool> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::protocol::xproto::{ConnectionExt, MapState};
    if screen::through_portal() {
        let hidden = std::time::Instant::now();
        return Box::new(move || hidden.elapsed() >= PORTAL_HIDE);
    }
    let window = match main.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
        Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
        _ => return Box::new(|| true),
    };
    let Ok((conn, _)) = x11rb::connect(None) else {
        return Box::new(|| true);
    };
    Box::new(move || {
        let attributes = conn.get_window_attributes(window).ok().and_then(|c| c.reply().ok());
        attributes.is_none_or(|a| a.map_state != MapState::VIEWABLE)
    })
}

/// On macOS: whether the window server has taken the main window off the screen. AppKit reports it
/// hidden as soon as it is ordered out, before the screen is composed without it.
#[cfg(target_os = "macos")]
fn off_screen_check(main: &WebviewWindow) -> Box<dyn FnMut() -> bool> {
    use objc2_app_kit::NSWindow;
    use objc2_core_graphics::{kCGNullWindowID, CGWindowListCreate, CGWindowListOption};
    let (tx, rx) = std::sync::mpsc::channel();
    let window = main.clone();
    let _ = main.run_on_main_thread(move || {
        // SAFETY: on the main thread; the live NSWindow of the open main window.
        let number = window
            .ns_window()
            .ok()
            .map(|w| unsafe { &*w.cast::<NSWindow>() }.windowNumber());
        let _ = tx.send(number);
    });
    let Some(number) = rx.recv().ok().flatten() else {
        return Box::new(|| true);
    };
    Box::new(move || {
        let Some(shown) = CGWindowListCreate(CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID) else {
            return true;
        };
        // SAFETY: indices below the count; the values are window numbers, not objects.
        !(0..shown.count()).any(|i| unsafe { shown.value_at_index(i) } as isize == number)
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn off_screen_check(_main: &WebviewWindow) -> impl FnMut() -> bool {
    || true
}

/// Acceptance builds: displays standing in for the system's, the overlays placed on them rather
/// than made full screen.
#[cfg(feature = "acceptance")]
static STAND_IN: Mutex<Option<Vec<Display>>> = Mutex::new(None);

#[cfg(feature = "acceptance")]
pub fn stand_in_displays(displays: Option<Vec<Display>>) {
    *STAND_IN.lock().unwrap() = displays;
}

/// Acceptance builds: while set, a capture opens its first overlay and holds back the others, as a
/// window system slow to create windows would.
#[cfg(feature = "acceptance")]
static HOLD_OVERLAYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "acceptance")]
pub fn hold_overlays(hold: bool) {
    HOLD_OVERLAYS.store(hold, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(feature = "acceptance")]
async fn overlays_released() {
    let _ = tauri::async_runtime::spawn_blocking(|| {
        while HOLD_OVERLAYS.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(10));
        }
    })
    .await;
}

#[cfg(not(feature = "acceptance"))]
async fn overlays_released() {}

/// The displays, and whether the overlays go full screen on them.
fn displays(app: &AppHandle) -> Result<(Vec<Display>, bool), ApiError> {
    #[cfg(feature = "acceptance")]
    if let Some(displays) = STAND_IN.lock().unwrap().clone() {
        return Ok((displays, false));
    }
    let monitors = app.available_monitors().map_err(|e| unavailable(e.to_string()))?;
    let displays: Vec<Display> = monitors
        .iter()
        .map(|m| Display {
            x: m.position().x,
            y: m.position().y,
            width: m.size().width,
            height: m.size().height,
            scale: m.scale_factor(),
        })
        .collect();
    if displays.is_empty() {
        return Err(unavailable("no screen"));
    }
    Ok((displays, true))
}

/// The pictures with the grid each shows, found side by side.
fn with_grids(pictures: Vec<DecodedImage>) -> Vec<(DecodedImage, Option<DetectedGrid>)> {
    std::thread::scope(|s| {
        let finding: Vec<_> = pictures
            .into_iter()
            .map(|p| {
                s.spawn(move || {
                    let found = detect_grid(&p.picture());
                    (p, found)
                })
            })
            .collect();
        finding.into_iter().map(|f| f.join().expect("grid detection")).collect()
    })
}

/// An overlay: on `display` in physical pixels (a logical placement is converted at the scale of
/// the display the window starts on), or where the window system puts it.
fn build_overlay(
    app: &AppHandle,
    label: &str,
    display: Option<&Display>,
    full_screen: bool,
) -> tauri::Result<WebviewWindow> {
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App("capture.html".into()))
        .grounded(app)
        .webview_data(app)
        .title("")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .focused(false)
        .disable_drag_drop_handler();
    if let Some(d) = display {
        let [x, y, width, height] = d.points();
        builder = builder.position(x, y).inner_size(width, height);
    }
    let window = builder.build()?;
    if let Some(d) = display {
        window.set_position(PhysicalPosition::new(d.x, d.y))?;
        window.set_size(PhysicalSize::new(d.width, d.height))?;
    }
    window.show()?;
    // Full screen on the display the window is on, without a Space of its own: macOS's native full
    // screen gives each window one, so with one set of Spaces for all displays only one overlay
    // would show at a time. Elsewhere this is the usual full screen.
    if full_screen {
        window.set_simple_fullscreen(true)?;
    }
    Ok(window)
}

/// Hides the main window when 抓取前隐藏主窗口 says so, takes the pictures and opens their
/// overlays for capture `capture`. An overlay built after that capture has ended (one of its
/// overlays closed while the others were still appearing) is closed at once, and no more are built.
async fn open(app: &AppHandle, capture: u64) -> Result<(), ApiError> {
    // The actual native capture owns suspension, including starts that bypass the current UI.
    if let Some(tool) = tsumego_tool::suspend_for_capture(app, capture).await.map_err(unavailable)? {
        tauri::async_runtime::spawn_blocking(move || {
            hide_window(&tool);
            #[cfg(windows)]
            set_transitions(&tool, true);
        }).await.map_err(|e| unavailable(e.to_string()))?;
    }
    let (displays, full_screen) = displays(app)?;
    let hide = app
        .state::<State>()
        .workbench
        .lock()
        .unwrap()
        .config()
        .tsumego
        .hides_main_window();
    if let Some(main) = app.get_webview_window("main").filter(|_| hide) {
        #[cfg(target_os = "linux")]
        tauri::async_runtime::spawn_blocking(screen::permit)
            .await
            .map_err(|e| unavailable(e.to_string()))?
            .map_err(unavailable)?;
        app.state::<Capture>().0.lock().unwrap().hid_main();
        tauri::async_runtime::spawn_blocking(move || hide_window(&main))
            .await
            .map_err(|e| unavailable(e.to_string()))?;
    }
    let areas = displays.clone();
    let pictures = tauri::async_runtime::spawn_blocking(move || {
        screen::capture(&areas).map(|pictures| match pictures {
            Pictures::Displays(each) => with_grids(each)
                .into_iter()
                .zip(areas.into_iter().map(Some))
                .collect::<Vec<_>>(),
            #[cfg(target_os = "linux")]
            Pictures::Desktop(all) => with_grids(vec![all]).into_iter().zip([None]).collect(),
        })
    })
    .await
    .map_err(|e| unavailable(e.to_string()))?
    .map_err(unavailable)?;
    let overlays: Vec<Overlay> = pictures
        .into_iter()
        .enumerate()
        .map(|(i, ((picture, detected), display))| Overlay {
            label: overlay_label(capture, i),
            picture: Arc::new(picture),
            detected,
            display,
        })
        .collect();
    let placed: Vec<(String, Option<Display>)> = overlays.iter().map(|o| (o.label.clone(), o.display)).collect();
    if !app.state::<Capture>().0.lock().unwrap().open(capture, overlays) {
        return Ok(());
    }
    for (i, (label, display)) in placed.iter().enumerate() {
        if i > 0 {
            overlays_released().await;
        }
        // A desktop's picture goes full screen wherever the window system puts it.
        let full = full_screen || display.is_none();
        let window = build_overlay(app, label, display.as_ref(), full)
            .map_err(|e| unavailable(format!("opening the capture window failed: {e}")))?;
        // The capture ended while this window was being built: its end did not see it.
        if app.state::<Capture>().0.lock().unwrap().overlay(label).is_none() {
            close_overlay(&window);
            return Ok(());
        }
    }
    focus_overlay(app);
    Ok(())
}

/// Gives the focus to the overlay on the display under the pointer, to its page as well as its
/// window: on Windows an overlay in front can leave the keyboard with the bare window, and Escape
/// never reaches the page.
fn focus_overlay(app: &AppHandle) {
    let pointer = app.cursor_position().ok().map(|p| (p.x, p.y));
    let label = app
        .state::<Capture>()
        .0
        .lock()
        .unwrap()
        .overlay_at(pointer)
        .map(str::to_owned);
    if let Some(overlay) = label.and_then(|l| app.get_webview_window(&l)) {
        let _ = overlay.set_focus();
        let page: &tauri::Webview = overlay.as_ref();
        let _ = page.set_focus();
    }
}

/// Closes an overlay, first giving back on macOS the menu bar and Dock as they were when it went
/// full screen.
fn close_overlay(overlay: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        let _ = overlay.with_webview(|page| outlive_close::keep(page.inner()));
        let _ = overlay.set_simple_fullscreen(false);
    }
    let _ = overlay.destroy();
}

/// macOS: leaving full screen resizes the page's view, for which WebKit queues a callback on the
/// main run loop. With accessibility on, WebKit crashes when the view's last reference goes while
/// that callback runs, as it can with the window destroyed right after. A reference of our own keeps
/// the view until the run loop has twice come to rest with the view out of its window.
#[cfg(target_os = "macos")]
mod outlive_close {
    use objc2::rc::Retained;
    use objc2_app_kit::NSView;
    use objc2_core_foundation::{
        kCFRunLoopCommonModes, CFRunLoop, CFRunLoopActivity, CFRunLoopObserver, CFRunLoopObserverContext,
    };
    use std::cell::Cell;
    use std::ffi::c_void;

    struct Kept {
        view: Retained<NSView>,
        /// Main run loops seen running, one inside the other: in the common modes, since [`keep`],
        /// with one counted for whatever ran then. An inner one can rest while a callback is on.
        depth: Cell<u32>,
        left_window: Cell<bool>,
    }

    /// Called on the main thread, as `with_webview` does, with the page's view.
    pub fn keep(view: *mut c_void) {
        let Some(run_loop) = CFRunLoop::main() else { return };
        // SAFETY: wry's `inner` is the page's live WKWebView, an NSView.
        let Some(view) = (unsafe { Retained::retain(view.cast::<NSView>()) }) else { return };
        let depth = Cell::new(u32::from(run_loop.current_mode().is_some()));
        let kept = Box::into_raw(Box::new(Kept { view, depth, left_window: Cell::new(false) }));
        let mut context = CFRunLoopObserverContext {
            version: 0,
            info: kept.cast(),
            retain: None,
            release: None,
            copyDescription: None,
        };
        let activities = CFRunLoopActivity::Entry | CFRunLoopActivity::BeforeWaiting | CFRunLoopActivity::Exit;
        // SAFETY: the context is copied; `kept` lives until `turn` has invalidated the observer.
        let observer = unsafe { CFRunLoopObserver::new(None, activities.0, true, 0, Some(turn), &mut context) };
        match observer {
            Some(observer) => run_loop.add_observer(Some(&observer), unsafe { kCFRunLoopCommonModes }),
            // SAFETY: no observer took `kept`.
            None => drop(unsafe { Box::from_raw(kept) }),
        }
    }

    unsafe extern "C-unwind" fn turn(observer: *mut CFRunLoopObserver, activity: CFRunLoopActivity, info: *mut c_void) {
        let info = info.cast::<Kept>();
        // SAFETY: `keep` made it, and it is freed only below, after the last call.
        let kept = unsafe { &*info };
        let depth = kept.depth.get();
        if activity == CFRunLoopActivity::Entry {
            kept.depth.set(depth + 1);
        } else if activity == CFRunLoopActivity::Exit {
            kept.depth.set(depth.saturating_sub(1));
        } else if depth <= 1 && kept.view.window().is_none() && kept.left_window.replace(true) {
            // SAFETY: the observer is valid during its call; invalidated, it does not call again.
            unsafe {
                (*observer).invalidate();
                drop(Box::from_raw(info));
            }
        }
    }
}

/// Undoes an ended capture: every overlay goes, and the main window comes back (shown again when it
/// was hidden) with the focus. Whether a capture ended.
fn finish(app: &AppHandle, ended: Option<Ended>) -> bool {
    let Some(ended) = ended else {
        return false;
    };
    // The last overlay to go full screen leaves first, so the first restores macOS's menu bar and
    // Dock as they were before the capture.
    for label in ended.overlays.iter().rev() {
        if let Some(overlay) = app.get_webview_window(label) {
            close_overlay(&overlay);
        }
    }
    if let Some(main) = app.get_webview_window("main") {
        if ended.main_hidden {
            show_main(&main);
        }
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
    tsumego_tool::resume_after_capture(app, ended.capture);
    true
}

/// Ends the running capture when `overlay` is one of its overlays. Whether it did.
fn end_from(app: &AppHandle, overlay: &str) -> bool {
    let ended = app.state::<Capture>().0.lock().unwrap().end_from(overlay);
    finish(app, ended)
}

/// Check the app's access without asking for it. Only macOS supplies this preflight.
#[tauri::command]
pub fn tsumego_capture_access() -> Option<bool> {
    #[cfg(target_os = "macos")]
    return Some(objc2_core_graphics::CGPreflightScreenCaptureAccess());
    #[cfg(not(target_os = "macos"))]
    None
}

/// 开始抓取 / Shift+T. Async: building a window inside a synchronous command deadlocks on Windows.
/// A capture already running takes the focus instead.
#[tauri::command]
pub async fn start_tsumego_capture(app: AppHandle) -> Result<(), ApiError> {
    let Some(capture) = app.state::<Capture>().0.lock().unwrap().begin() else {
        focus_overlay(&app);
        return Ok(());
    };
    let opened = open(&app, capture).await;
    if opened.is_err() {
        let ended = app.state::<Capture>().0.lock().unwrap().end(capture);
        finish(&app, ended);
    }
    opened
}

/// What an overlay's page starts from.
#[derive(Serialize)]
pub struct OverlayStart {
    language: Language,
    /// The saved recognition settings, 灵敏度 among them.
    settings: CaptureSettings,
    detected: Option<DetectedGrid>,
    /// The picture is the display under the overlay: shown at its own size, frozen.
    frozen: bool,
}

/// What the asking overlay starts from. Its page is up, so the window is on screen: the focus goes
/// to the overlay under the pointer again, which a window system may have refused while the
/// overlays were still appearing.
#[tauri::command]
pub fn tsumego_capture_overlay(app: AppHandle, window: WebviewWindow) -> Result<OverlayStart, ApiError> {
    let (detected, frozen) = {
        let capture = app.state::<Capture>();
        let session = capture.0.lock().unwrap();
        let overlay = session
            .overlay(window.label())
            .ok_or_else(|| unavailable("no capture in progress"))?;
        (overlay.detected, overlay.display.is_some())
    };
    focus_overlay(&app);
    let state = app.state::<State>();
    let workbench = state.workbench.lock().unwrap();
    Ok(OverlayStart {
        language: workbench.active_language(),
        settings: workbench.capture_settings(),
        detected,
        frozen,
    })
}

fn picture(app: &AppHandle, window: &WebviewWindow) -> Option<Arc<DecodedImage>> {
    let capture = app.state::<Capture>();
    let session = capture.0.lock().unwrap();
    session.overlay(window.label()).map(|o| Arc::clone(&o.picture))
}

/// The overlay's picture ([`picture_response`]).
#[tauri::command]
pub fn tsumego_capture_picture(app: AppHandle, window: WebviewWindow) -> Result<Response, ApiError> {
    let picture = picture(&app, &window).ok_or_else(|| unavailable("no capture in progress"))?;
    Ok(picture_response(&picture))
}

/// The stones read in the overlay's picture ([`read_stones`]).
#[tauri::command]
pub async fn tsumego_capture_preview(
    app: AppHandle,
    window: WebviewWindow,
    grid: CalibrationGrid,
    settings: CaptureSettings,
) -> Option<Vec<u8>> {
    read_stones(picture(&app, &window)?, grid, settings).await
}

/// The problem in the overlay's picture ([`read_problem`]).
#[tauri::command]
pub async fn tsumego_capture_problem(
    app: AppHandle,
    window: WebviewWindow,
    grid: CalibrationGrid,
    direction: u8,
    settings: CaptureSettings,
) -> Result<CapturedProblem, ApiError> {
    read_problem(picture(&app, &window), grid, direction, settings).await
}

/// The finished capture as the main window receives it.
#[derive(Clone, Serialize)]
pub struct CaptureDone {
    problem: CapturedProblem,
    /// 灵敏度 as the calibration left it.
    sensitivity: i32,
}

/// 导入题面 on an overlay: the capture ends and the main window enters the problem. An overlay of
/// no running capture changes nothing.
#[tauri::command]
pub async fn tsumego_capture_finish(app: AppHandle, window: WebviewWindow, problem: CapturedProblem, sensitivity: i32) {
    if end_from(&app, window.label()) {
        let _ = app.emit_to("main", DONE_EVENT, CaptureDone { problem, sensitivity });
    }
}

/// Escape or 取消 on an overlay.
#[tauri::command]
pub async fn tsumego_capture_cancel(app: AppHandle, window: WebviewWindow) {
    end_from(&app, window.label());
}

/// An overlay's own close request (`label` its window's) ends its capture.
pub fn overlay_closing(app: &AppHandle, label: &str) {
    end_from(app, label);
}

/// 抓取前隐藏主窗口 as a capture would take it now.
#[tauri::command]
pub fn tsumego_capture_hide_main(app: AppHandle) -> bool {
    app.state::<State>().workbench.lock().unwrap().config().tsumego.hides_main_window()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A primary display and, to its left and a little lower, one at 150 %.
    const PRIMARY: Display = Display {
        x: 0,
        y: 0,
        width: 2560,
        height: 1440,
        scale: 1.0,
    };
    const LEFT: Display = Display {
        x: -2880,
        y: 180,
        width: 2880,
        height: 1620,
        scale: 1.5,
    };

    fn overlay(label: &str, display: Option<Display>) -> Overlay {
        Overlay {
            label: label.into(),
            picture: Arc::new(DecodedImage {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            }),
            detected: None,
            display,
        }
    }

    /// A capture opened on `displays`, and its number.
    fn open_on(displays: &[Display], main_hidden: bool) -> (Session, u64) {
        let mut s = Session::default();
        let capture = s.begin().expect("no capture runs");
        if main_hidden {
            s.hid_main();
        }
        assert!(s.open(
            capture,
            displays
                .iter()
                .enumerate()
                .map(|(i, d)| overlay(&overlay_label(capture, i), Some(*d)))
                .collect(),
        ));
        (s, capture)
    }

    #[test]
    fn each_display_maps_its_physical_pixels_through_its_own_scale() {
        // A window covering the 150 % display is 1920 × 1080 points, from (-1920, 120).
        assert_eq!(LEFT.points(), [-1920.0, 120.0, 1920.0, 1080.0]);
        assert_eq!(PRIMARY.points(), [0.0, 0.0, 2560.0, 1440.0]);
        // Physical points belong to one display each, the edge to the one it starts.
        assert!(LEFT.contains(-1.0, 300.0) && !PRIMARY.contains(-1.0, 300.0));
        assert!(PRIMARY.contains(0.0, 300.0) && !LEFT.contains(0.0, 300.0));
        assert!(!LEFT.contains(-100.0, 179.0), "above the lower display");
        assert!(LEFT.contains(-2880.0, 1799.0) && !LEFT.contains(-2880.0, 1800.0));
    }

    #[test]
    fn the_overlay_under_the_pointer_takes_the_focus() {
        let (s, c) = open_on(&[PRIMARY, LEFT], false);
        let (first, second) = (overlay_label(c, 0), overlay_label(c, 1));
        assert_eq!(s.overlay_at(Some((-100.0, 900.0))), Some(second.as_str()));
        assert_eq!(s.overlay_at(Some((100.0, 900.0))), Some(first.as_str()));
        // Off every display, or the pointer unknown: the first.
        assert_eq!(s.overlay_at(Some((-100.0, 10.0))), Some(first.as_str()));
        assert_eq!(s.overlay_at(None), Some(first.as_str()));
        // A desktop's one overlay has no display.
        let mut desktop = Session::default();
        let capture = desktop.begin().unwrap();
        desktop.open(capture, vec![overlay(&overlay_label(capture, 0), None)]);
        assert_eq!(
            desktop.overlay_at(Some((5.0, 5.0))),
            Some(overlay_label(capture, 0).as_str())
        );
    }

    #[test]
    fn ending_closes_every_overlay_once_and_shows_a_hidden_main_window() {
        // Finishing, Escape and an overlay's close all end the capture this way.
        let (mut s, c) = open_on(&[PRIMARY, LEFT], true);
        let (first, second) = (overlay_label(c, 0), overlay_label(c, 1));
        assert_eq!(s.begin(), None, "a second capture waits for this one");
        assert!(s.overlay(&second).is_some());
        assert_eq!(
            s.end_from(&second),
            Some(Ended {
                capture: c,
                overlays: vec![first.clone(), second.clone()],
                main_hidden: true
            })
        );
        assert_eq!(s.end_from(&first), None, "ended once");
        assert_eq!(s.end(c), None, "ended once");
        assert!(s.overlay(&first).is_none());
        // With the main window left in view there is nothing to show again.
        let (mut s, c) = open_on(&[PRIMARY], false);
        assert_eq!(
            s.end_from(&overlay_label(c, 0)),
            Some(Ended {
                capture: c,
                overlays: vec![overlay_label(c, 0)],
                main_hidden: false
            })
        );
        // A start that fails before the overlays (no picture) still shows the hidden window.
        let mut s = Session::default();
        let capture = s.begin().unwrap();
        s.hid_main();
        assert_eq!(
            s.end(capture),
            Some(Ended {
                capture,
                overlays: vec![],
                main_hidden: true
            })
        );
        assert!(s.begin().is_some(), "the next capture can start");
    }

    #[test]
    fn what_is_left_of_an_ended_capture_never_acts_on_the_next() {
        // The first overlay of two closes while the second is still being built.
        let (mut s, earlier) = open_on(&[PRIMARY, LEFT], false);
        let (first, second) = (overlay_label(earlier, 0), overlay_label(earlier, 1));
        assert!(s.end_from(&first).is_some());
        // The second, built afterwards, belongs to no capture: it is closed at once.
        assert!(s.overlay(&second).is_none());
        assert_eq!(s.end_from(&second), None);
        // The next capture's overlays have labels of their own; a finish, cancel or close from
        // the earlier capture's windows, or the end of its failed start, leaves it running.
        let next = s.begin().unwrap();
        let current = overlay_label(next, 0);
        assert!(
            current != first && current != second,
            "each capture labels its own overlays"
        );
        assert!(
            !s.open(earlier, vec![overlay(&first, Some(PRIMARY))]),
            "the earlier start is over"
        );
        assert!(s.open(next, vec![overlay(&current, Some(PRIMARY))]));
        assert_eq!(s.end_from(&first), None);
        assert_eq!(s.end_from(&second), None);
        assert_eq!(s.end(earlier), None);
        assert!(s.overlay(&current).is_some(), "still running");
        assert!(s.end_from(&current).is_some());
    }

    #[test]
    fn the_capture_waits_only_until_the_hidden_window_has_left_the_screen() {
        let run = |gone_after: usize| {
            let mut checks = 0;
            let mut slept = Vec::new();
            let held = wait_until(
                || {
                    checks += 1;
                    checks > gone_after
                },
                |d| slept.push(d),
            );
            (held, slept)
        };
        // Left in view, or already gone: no wait at all.
        assert_eq!(run(0), (true, vec![]));
        // Gone at the fourth check: three short polls, nothing fixed.
        assert_eq!(run(3), (true, vec![HIDE_POLL; 3]));
        // Never gone: the wait gives up at its limit.
        let (held, slept) = run(usize::MAX);
        assert!(!held);
        assert_eq!(slept.iter().sum::<Duration>(), HIDE_LIMIT);
    }
}
