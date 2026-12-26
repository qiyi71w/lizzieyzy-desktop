//! The panel's own window, owned by the main one. The page owns no workbench operations: it can
//! report scoped input to the main page and ask for its own window to be moved, minimized, closed
//! or made as high as its content.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use lizzie_core::settings::WindowPlacement;
use lizzie_core::workbench::Workbench;
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::{Shared, State as AppState};
use crate::storage::WebviewData;

#[cfg(target_os = "linux")]
mod wayland;

pub(super) const LABEL: &str = "tsumego-tool";
const PAGE: &str = "tsumego-tool.html";
/// The content's width, and the title bar's height (logical).
const WIDTH: f64 = 342.0;
const BAR: f64 = 32.0;
/// How much of the title bar must lie on a work area (logical) for a kept position to be used.
const REACH: (f64, f64) = (80.0, 16.0);
/// A first place inside the main window: in from its right edge, and below its own window bar.
const INSET: (f64, f64) = (8.0, 40.0);
/// GTK can report a window it shows again at the screen's corner before it is where it was put.
const APPEARING: Duration = Duration::from_secs(1);
/// How often it is asked whether the user still moves the window.
const MOVING: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Host {
    // Creating a webview is asynchronous on Windows. Serialize main's actions across that gap;
    // window events and capture can still run while the hidden webview is being constructed.
    actions: tokio::sync::Mutex<()>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    tool: Option<Tool>,
    capture: Option<u64>,
    closing: Option<tokio::sync::oneshot::Sender<()>>,
    exiting: bool,
    /// The monitor of the panel on Wayland.
    #[cfg(target_os = "linux")]
    screen: Option<wayland::Screen>,
    /// A question for its room is out, and the one wanted after it: beside the panel, or the main window?
    #[cfg(target_os = "linux")]
    asking: Option<Option<bool>>,
}

struct Tool {
    token: String,
    /// The main page shows it: not while a dialog is over the workbench.
    visible: bool,
    /// The user minimized it. An owned window has no taskbar button to be minimized to, and X11
    /// window managers minimize its owner with it, so it is hidden everywhere until asked for.
    minimized: bool,
    /// It takes the keyboard once it is on the screen.
    focus: bool,
    /// The content's whole height (logical); not shown before it is known.
    height: Option<f64>,
    place: Place,
    /// It looks again whether the user still moves the window.
    waiting: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Action {
    Open,
    Show,
    Hide,
    Close,
    /// Gives it the keyboard, unless the user minimized it.
    Focus,
    /// Brings it back from minimized, with the keyboard.
    Restore,
}

/// What the page asks of its own window.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Request {
    Drag,
    Minimize,
    Close,
    Height { height: f64 },
}

/// All local pages normally share app commands. Restrict both ends here, before the command
/// dispatcher can deserialize or run any unrelated command on the tool page. Plugin commands
/// are independently checked by Tauri against the page's capability.
fn allows(label: &str, command: &str) -> bool {
    match command {
        "tsumego_tool" => label == "main",
        "tsumego_tool_input" | "tsumego_tool_window" => label == LABEL,
        _ => label != LABEL,
    }
}

pub(super) fn gate(invoke: tauri::ipc::Invoke, dispatch: &impl Fn(tauri::ipc::Invoke) -> bool) -> bool {
    if allows(invoke.message.webview_ref().label(), invoke.message.command()) {
        dispatch(invoke)
    } else {
        invoke.resolver.reject("command not permitted from this webview");
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

impl Rect {
    fn new(position: PhysicalPosition<i32>, size: PhysicalSize<u32>) -> Self {
        Self { x: position.x.into(), y: position.y.into(), w: size.width.into(), h: size.height.into() }
    }

    fn right(self) -> i64 { self.x + self.w }
    fn bottom(self) -> i64 { self.y + self.h }

    fn overlap_y(self, other: Self) -> i64 {
        (self.bottom().min(other.bottom()) - self.y.max(other.y)).max(0)
    }

    fn overlap(self, other: Self) -> i64 {
        (self.right().min(other.right()) - self.x.max(other.x)).max(0) * self.overlap_y(other)
    }

    fn distance(self, x: i64, y: i64) -> i64 {
        (self.x - x).max(x - self.right()).max(0) + (self.y - y).max(y - self.bottom()).max(0)
    }

    fn position(self) -> PhysicalPosition<i32> {
        PhysicalPosition::new(self.x as i32, self.y as i32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WorkArea {
    bounds: Rect,
    scale: f64,
}

fn physical(logical: f64, scale: f64) -> i64 { (logical * scale).round() as i64 }

impl WorkArea {
    fn width(&self) -> i64 { physical(WIDTH, self.scale) }
    fn title(&self, at: PhysicalPosition<i32>) -> Rect {
        Rect { x: at.x.into(), y: at.y.into(), w: self.width(), h: physical(BAR, self.scale) }
    }
}

/// Right of the main window where a work area has room there, else inside it at the right.
fn first_place(main: Rect, areas: &[WorkArea]) -> Option<PhysicalPosition<i32>> {
    let beside = areas.iter().filter(|area| {
        area.bounds.overlap_y(main) > 0 && main.right() >= area.bounds.x && main.right() + area.width() <= area.bounds.right()
    }).max_by_key(|area| area.bounds.overlap_y(main));
    let (x, y) = if let Some(area) = beside {
        (main.right(), main.y.max(area.bounds.y))
    } else {
        let area = areas.iter().max_by_key(|area| (area.bounds.overlap(main), -area.bounds.distance(main.x, main.y)))?;
        let right = main.right().min(area.bounds.right()) - physical(INSET.0, area.scale);
        ((right - area.width()).max(area.bounds.x), main.y.max(area.bounds.y) + physical(INSET.1, area.scale))
    };
    Some(PhysicalPosition::new(x as i32, y as i32))
}

fn reachable(at: PhysicalPosition<i32>, areas: &[WorkArea]) -> bool {
    areas.iter().any(|area| {
        let title = area.title(at);
        title.right().min(area.bounds.right()) - title.x.max(area.bounds.x) >= physical(REACH.0, area.scale)
            && title.overlap_y(area.bounds) >= physical(REACH.1, area.scale)
    })
}

/// Where the window is and belongs, in physical pixels.
#[derive(Default)]
struct Place {
    /// Where the user, or the first opening, put it.
    home: Option<PhysicalPosition<i32>>,
    /// Its end is kept on the work area. A place the user puts it is left alone, wherever that is,
    /// until its content or the screens change.
    bound: bool,
    /// The content's height it was last settled for (logical).
    height: Option<f64>,
    /// Where this program last put it, and where it was before while that move is under way.
    placed: Option<PhysicalPosition<i32>>,
    moving_from: Option<PhysicalPosition<i32>>,
    /// Shown at this time and not yet seen where it was put.
    appearing: Option<Instant>,
    size: Option<PhysicalSize<u32>>,
    areas: Vec<WorkArea>,
    /// The main window's position: AppKit carries an owned window along with it.
    owner: Option<PhysicalPosition<i32>>,
}

impl Place {
    fn kept(saved: Option<WindowPlacement>) -> Self {
        Self {
            home: saved.map(|p| PhysicalPosition::new(p.x, p.y)),
            size: saved.map(|p| PhysicalSize::new(p.width, p.height)),
            ..Self::default()
        }
    }

    fn to_keep(&self) -> Option<WindowPlacement> {
        let (at, size) = (self.placed?, self.size?);
        Some(WindowPlacement { x: at.x, y: at.y, width: size.width, height: size.height, maximized: false })
    }

    fn area(&self, at: PhysicalPosition<i32>) -> Option<WorkArea> {
        self.areas.iter().copied().min_by_key(|area| {
            let title = area.title(at);
            area.bounds.distance(title.x + title.w / 2, title.y + title.h / 2)
        })
    }

    /// The shown window is at `at`: when this program did not put it there, the user did.
    fn observe(&mut self, at: PhysicalPosition<i32>) {
        if self.placed == Some(at) { self.appearing = None; }
        if self.moving_from == Some(at) || self.appearing.is_some_and(|since| since.elapsed() < APPEARING) { return; }
        (self.moving_from, self.appearing) = (None, None);
        if self.placed == Some(at) { return; }
        self.placed = Some(at);
        self.home = Some(at);
        self.bound = false;
    }

    /// Whether `settle` has something new to answer for.
    fn unsettled(&self, areas: &[WorkArea], height: f64) -> bool {
        self.areas != areas || self.height != Some(height)
    }

    /// The bounds for content `height` high (logical), at `scale` or else its work area's. A
    /// position the displays no longer reach is given up for the first one.
    fn settle(&mut self, main: Rect, areas: Vec<WorkArea>, scale: Option<f64>, height: f64) -> Option<Rect> {
        if self.unsettled(&areas, height) {
            (self.height, self.bound) = (Some(height), true);
            if self.areas != areas {
                self.areas = areas;
                self.home = self.home.filter(|home| reachable(*home, &self.areas)).or_else(|| first_place(main, &self.areas));
            }
        }
        let home = self.home?;
        let area = self.area(home)?;
        let scale = scale.unwrap_or(area.scale);
        let h = ((height * scale).ceil() as i64).clamp(1, area.bounds.h);
        let mut y = i64::from(home.y);
        if self.bound { y = y.min(area.bounds.bottom() - h).max(area.bounds.y); }
        Some(Rect { x: home.x.into(), y, w: physical(WIDTH, scale), h })
    }
}

fn work_areas(_app: &AppHandle, main: &WebviewWindow, _window: &WebviewWindow, main_rect: Rect) -> tauri::Result<Vec<WorkArea>> {
    #[cfg(target_os = "linux")]
    if let Some(area) = wayland::area(_app, main, _window)? { return Ok(vec![area]); }
    let mut areas: Vec<_> = main.available_monitors()?.iter().filter_map(|monitor| {
        let work = monitor.work_area();
        (work.size.width > 0 && work.size.height > 0).then(|| WorkArea { bounds: Rect::new(work.position, work.size), scale: monitor.scale_factor() })
    }).collect();
    if areas.is_empty() { areas.push(WorkArea { bounds: main_rect, scale: main.scale_factor()? }); }
    Ok(areas)
}

fn local_page(url: &Url, dev: Option<&Url>) -> bool {
    let app = if cfg!(windows) {
        url.scheme() == "http" && url.host_str() == Some("tauri.localhost") && url.port().is_none()
    } else {
        url.scheme() == "tauri" && url.host_str() == Some("localhost") && url.port().is_none()
    };
    let dev = dev.is_some_and(|base| {
        let loopback = base.host_str() == Some("localhost")
            || base.host_str().and_then(|host| host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok()).is_some_and(|ip| ip.is_loopback());
        loopback && url.scheme() == base.scheme() && url.host() == base.host() && url.port() == base.port()
    });
    (app || dev) && url.path().strip_prefix('/') == Some(PAGE) && url.username().is_empty() && url.password().is_none() && url.query().is_none()
}

fn create(app: &AppHandle, main: &WebviewWindow, title: String) -> tauri::Result<WebviewWindow> {
    let dev = if tauri::is_dev() { app.config().build.dev_url.clone() } else { None };
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(PAGE.into()))
        .title(title)
        .inner_size(WIDTH, 600.0)
        .visible(false)
        .focused(false)
        .decorations(false)
        // GTK never makes a window that cannot be resized lower than it was created: there `sync`
        // gives it one size at a time instead.
        .resizable(cfg!(target_os = "linux"))
        .minimizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        // macOS: as the main window's.
        .accept_first_mouse(true)
        .disable_drag_drop_handler()
        .webview_data(app)
        .devtools(false)
        .on_navigation(move |url| local_page(url, dev.as_ref()))
        .on_new_window(|_, _| NewWindowResponse::Deny);
    // A real HWND owner, rather than a child HWND that would clip to the main client area.
    #[cfg(windows)]
    let window = window.owner(main)?;
    #[cfg(not(windows))]
    let window = window.parent(main)?;
    window.build()
}

#[cfg(not(target_os = "macos"))]
fn show(_main: &WebviewWindow, window: &WebviewWindow) -> tauri::Result<()> {
    // X11 window managers minimize it with its owner. GTK keeps that while it is hidden, and would
    // show it minimized, taking the owner away again.
    #[cfg(target_os = "linux")]
    window.unminimize()?;
    window.show()
}

#[cfg(target_os = "macos")]
fn show(main: &WebviewWindow, window: &WebviewWindow) -> tauri::Result<()> {
    use objc2_app_kit::{NSWindow, NSWindowOrderingMode};
    let (main, window) = (main.ns_window()?, window.ns_window()?);
    // SAFETY: this runs on the main thread, and both handles belong to live NSWindows.
    let (main, window) = unsafe { (&*main.cast::<NSWindow>(), &*window.cast::<NSWindow>()) };
    window.orderFront(None);
    // AppKit removed the child when it was ordered out. Reattach without making it key.
    if window.parentWindow().is_none() {
        unsafe { main.addChildWindow_ordered(window, NSWindowOrderingMode::Above) };
    }
    Ok(())
}

/// Where a window is seen. The outer bounds on Windows count borders around an undecorated window
/// that nobody sees.
fn seen(window: &WebviewWindow) -> tauri::Result<Rect> {
    Ok(if cfg!(windows) {
        Rect::new(window.inner_position()?, window.inner_size()?)
    } else {
        Rect::new(window.outer_position()?, window.outer_size()?)
    })
}

/// Whether this program is in front, or none is. Elsewhere than on Windows it is not asked.
fn in_front() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::{System::Threading::GetCurrentProcessId, UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId}};
        let mut process = 0;
        // SAFETY: the calls only read, and `process` outlives them.
        unsafe {
            let front = GetForegroundWindow();
            GetWindowThreadProcessId(front, Some(&mut process));
            front.is_invalid() || process == GetCurrentProcessId()
        }
    }
    #[cfg(not(windows))]
    true
}

/// Reconcile the window with the user's intent, its owner's visibility, capture and its content's
/// height. Calls run on the UI thread, so a close or a newer capture cannot race and reveal an
/// obsolete window.
fn sync(app: &AppHandle) -> tauri::Result<()> {
    let (Some(main), Some(window)) = (app.get_webview_window("main"), app.get_webview_window(LABEL)) else {
        return Ok(());
    };
    let away = main.is_minimized()?;
    // Windows takes owned windows away with their owner and brings them back without the focus.
    if cfg!(windows) && away { return Ok(()); }
    let main_shown = main.is_visible()? && !away;
    let visible = window.is_visible()?;
    let (outer, at, inner) = (window.outer_position()?, seen(&window)?.position(), window.inner_size()?);
    let scale = if visible { Some(window.scale_factor()?) } else { None };
    let main_rect = seen(&main)?;
    let owner = main_rect.position();
    let areas = work_areas(app, &main, &window, main_rect)?;
    // Window calls below can send events, which come back here: not under the lock.
    let (target, focus) = {
        let host = app.state::<Host>();
        let mut state = host.state.lock().unwrap();
        let available = !state.exiting && state.capture.is_none() && main_shown;
        let Some(tool) = state.tool.as_mut() else { return Ok(()); };
        let place = &mut tool.place;
        let carried = cfg!(target_os = "macos") && place.owner.replace(owner) != Some(owner);
        let height = tool.height.filter(|_| available && tool.visible && !tool.minimized);
        if let Some(height) = height.filter(|_| visible) {
            if !carried { place.observe(at); }
            // Not out of the user's hand: what changed is answered once they let go.
            if place.unsettled(&areas, height) && (tool.waiting || being_moved(&window)) {
                if !std::mem::replace(&mut tool.waiting, true) { sync_once_let_go(app); }
                return Ok(());
            }
        }
        let target = height.and_then(|height| {
            let bounds = place.settle(main_rect, areas, scale, height)?;
            let (position, size) = (bounds.position(), PhysicalSize::new(bounds.w as u32, bounds.h as u32));
            if position != at { place.moving_from = Some(at); }
            place.placed = Some(position);
            if !visible { place.appearing = Some(Instant::now()); }
            // A window manager that keeps its own size is asked once.
            let resize = place.size.replace(size) != Some(size) || cfg!(windows) || !visible;
            Some((position, size, resize))
        });
        (target, tool.focus)
    };
    let Some((position, size, resize)) = target else {
        if visible { window.hide()?; }
        return Ok(());
    };
    // GTK forgets where a hidden window was, and still reports it there.
    if position != at || !visible {
        window.set_position(PhysicalPosition::new(outer.x + position.x - at.x, outer.y + position.y - at.y))?;
    }
    // The desktop would else stretch it: at the screen's edges, or by its own shortcuts.
    #[cfg(target_os = "linux")]
    if resize {
        let (w, h) = (tauri::PhysicalUnit(size.width as i32), tauri::PhysicalUnit(size.height as i32));
        window.set_size_constraints(tauri::WindowSizeConstraints {
            min_width: Some(w.into()), min_height: Some(h.into()), max_width: Some(w.into()), max_height: Some(h.into()),
        })?;
    }
    if resize && size != inner { window.set_size(size)?; }
    if !visible {
        #[cfg(target_os = "linux")]
        wayland::opening(app);
        show(&main, &window)?;
    }
    // GTK shows it later, and only then can it take the keyboard: `on_mapped` comes back here.
    if focus && window.is_visible()? {
        // A program the user went to meanwhile keeps the keyboard.
        if in_front() {
            window.set_focus()?;
            // WebView2 does not take the keyboard with its window the first time.
            let page: &tauri::Webview = window.as_ref();
            page.set_focus()?;
        }
        if let Some(tool) = app.state::<Host>().state.lock().unwrap().tool.as_mut() { tool.focus = false; }
        #[cfg(target_os = "linux")]
        ask_focus_again(app);
    }
    Ok(())
}

/// The keyboard asked for may be refused: by openbox for a window only just shown, and by GNOME when
/// the key that asked for it is already up again, for Wayland wants the user's very last key or press.
/// Asked again a few times, only while the main window has the keyboard: a program the user went to
/// keeps it.
#[cfg(target_os = "linux")]
fn ask_focus_again(app: &AppHandle) {
    let Some(token) = app.state::<Host>().state.lock().unwrap().tool.as_ref().map(|tool| tool.token.clone()) else { return; };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for _ in 0..5 {
            tokio::time::sleep(MOVING).await;
            let token = token.clone();
            let asked = on_main(&app, move |app| {
                let (Some(main), Some(window)) = (app.get_webview_window("main"), app.get_webview_window(LABEL)) else { return Ok(false); };
                let wanted = {
                    let host = app.state::<Host>();
                    let state = host.state.lock().unwrap();
                    state.capture.is_none() && state.tool.as_ref().is_some_and(|tool| tool.token == token && tool.visible && !tool.minimized)
                };
                if !wanted || window.is_focused().map_err(message)? || !main.is_focused().map_err(message)? { return Ok(false); }
                window.set_focus().map_err(message)?;
                Ok(true)
            }).await;
            if asked != Ok(true) { break; }
        }
    });
}

/// Whether the user is moving the window. On X11 the button held tells, whatever it holds; on
/// Wayland windows are not placed from here.
#[cfg(target_os = "linux")]
fn being_moved(window: &WebviewWindow) -> bool {
    use gtk::prelude::*;
    let Some(window) = window.gtk_window().ok().and_then(|window| window.window()) else { return false; };
    let display = window.display();
    display.type_().name() == "GdkX11Display"
        && display.default_seat().and_then(|seat| seat.pointer())
            .is_some_and(|pointer| window.device_position(&pointer).3.contains(gtk::gdk::ModifierType::BUTTON1_MASK))
}

#[cfg(windows)]
fn being_moved(_window: &WebviewWindow) -> bool {
    use windows::Win32::{System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::{GUI_INMOVESIZE, GUITHREADINFO, GetGUIThreadInfo}};
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: `info` is a live structure of the size it states. Calls run on the windows' thread.
    unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut info).is_ok() && info.flags.contains(GUI_INMOVESIZE) }
}

#[cfg(target_os = "macos")]
fn being_moved(_window: &WebviewWindow) -> bool {
    objc2_app_kit::NSEvent::pressedMouseButtons() & 1 != 0
}

/// A move's end need not send an event, and on X11 where it ended is told only after the button is
/// let go: waits for that too.
fn sync_once_let_go(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(MOVING).await;
            let moved = on_main(&app, |app| Ok(app.get_webview_window(LABEL).is_some_and(|window| being_moved(&window)))).await;
            if moved != Ok(true) { break; }
        }
        tokio::time::sleep(MOVING).await;
        let _ = on_main(&app, |app| {
            if let Some(tool) = app.state::<Host>().state.lock().unwrap().tool.as_mut() { tool.waiting = false; }
            sync(app).map_err(message)
        }).await;
    });
}

/// A window shown again where it was sends no other event once it is on the screen.
#[cfg(target_os = "linux")]
fn on_mapped(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    use gtk::prelude::*;
    let (shown, entered) = (app.clone(), app.clone());
    let window = window.gtk_window()?;
    window.connect_map_event(move |_, _| {
        changed(&shown);
        gtk::glib::Propagation::Proceed
    });
    window.add_events(gtk::gdk::EventMask::ENTER_NOTIFY_MASK);
    window.connect_enter_notify_event(move |window, _| {
        wayland::entered(&entered, window);
        gtk::glib::Propagation::Proceed
    });
    Ok(())
}

async fn on_main<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || { let _ = send.send(work(&handle)); }).map_err(message)?;
    receive.await.map_err(message)?
}

fn message(error: impl std::fmt::Display) -> String { error.to_string() }

fn valid_token(token: &str) -> bool {
    // The main page supplies crypto.randomUUID(), valid within a Tauri event name.
    token.len() == 36 && token.bytes().enumerate().all(|(i, b)| {
        if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() }
    })
}

#[tauri::command]
pub(super) async fn tsumego_tool(app: AppHandle, action: Action, title: String, nonce: Option<String>) -> Result<(), String> {
    let host = app.state::<Host>();
    let _serial = host.actions.lock().await;
    // Read or save placement while actions are serialized, before asking the UI thread to
    // change the window. The UI thread must not wait for the workbench in these callbacks.
    if let Action::Close = action {
        let shared = app.state::<AppState>();
        capture(&app, &shared, &mut shared.workbench.lock().unwrap());
        let destroyed = on_main(&app, |app| {
            let host = app.state::<Host>();
            let mut state = host.state.lock().unwrap();
            state.tool = None;
            let Some(window) = app.get_webview_window(LABEL) else { return Ok(None); };
            let (send, receive) = tokio::sync::oneshot::channel();
            window.destroy().map_err(message)?;
            state.closing = Some(send);
            Ok(Some(receive))
        }).await?;
        if let Some(destroyed) = destroyed { destroyed.await.map_err(message)?; }
        return Ok(());
    }
    if let Action::Open = action {
        let token = nonce.filter(|token| valid_token(token)).ok_or("invalid tool window nonce")?;
        let saved = app.state::<AppState>().workbench.lock().unwrap().persisted().tsumego_panel;
        on_main(&app, move |app| {
            let host = app.state::<Host>();
            let mut state = host.state.lock().unwrap();
            if state.exiting {
                return Err("workbench is exiting".into());
            }
            if state.tool.is_some() {
                return Err("close the previous tool window first".into());
            }
            state.tool = Some(Tool { token, visible: false, minimized: false, focus: false, height: None, place: Place::kept(saved), waiting: false });
            Ok(())
        }).await?;
        let window = app.get_webview_window("main").ok_or_else(|| "workbench window is closed".to_owned())
            .and_then(|main| create(&app, &main, title).map_err(message));
        return on_main(&app, move |app| {
            let host = app.state::<Host>();
            let mut state = host.state.lock().unwrap();
            match window {
                Ok(window) if state.exiting => {
                    drop(state);
                    window.destroy().map_err(message)?;
                    Err("workbench is exiting".into())
                }
                Ok(_window) => {
                    #[cfg(target_os = "linux")]
                    on_mapped(app, &_window).map_err(message)?;
                    Ok(())
                }
                Err(error) => {
                    state.tool = None;
                    Err(error)
                }
            }
        }).await;
    }

    on_main(&app, move |app| {
        let Some(window) = app.get_webview_window(LABEL) else { return Ok(()); };
        {
            let host = app.state::<Host>();
            let mut state = host.state.lock().unwrap();
            let Some(tool) = state.tool.as_mut() else { return Ok(()); };
            match action {
                Action::Show => tool.visible = true,
                Action::Hide => tool.visible = false,
                Action::Focus => tool.focus = !tool.minimized,
                Action::Restore => {
                    tool.minimized = false;
                    tool.focus = true;
                }
                Action::Open | Action::Close => (),
            }
        }
        // A desktop's own shortcut may have minimized it.
        if matches!(action, Action::Restore) && window.is_minimized().map_err(message)? {
            window.unminimize().map_err(message)?;
        }
        sync(app).map_err(message)
    }).await
}

fn relay(app: &AppHandle, token: &str, input: Value) -> tauri::Result<()> {
    // Tauri's Any listener may see a targeted event even on another webview: the listener name,
    // not emit_to's destination alone, is what keeps this session's events private.
    app.emit_to("main", &format!("tsumego-tool-input:{token}"), input)
}

fn scoped_input(input: &Value) -> Option<&str> {
    let fields = input.as_object()?;
    let kind = fields.get("kind")?.as_str()?;
    let allowed = |names: &[&str]| fields.keys().all(|name| names.contains(&name.as_str()));
    let versioned = || fields.get("version").is_some_and(Value::is_u64);
    match kind {
        "ready" if allowed(&["kind", "token"]) => Some(kind),
        "action" if versioned()
            && allowed(&[
                "kind", "token", "version", "event", "key", "field", "value", "edit", "editEpoch", "press",
                "shift", "ctrl", "alt", "meta",
            ])
            && matches!(fields.get("event").and_then(Value::as_str), Some("click" | "change" | "draft" | "key"))
            && match fields["event"].as_str() {
                Some("draft" | "change") => fields.get("edit").is_some_and(Value::is_u64)
                    && fields.get("editEpoch").is_some_and(Value::is_u64) && fields.contains_key("value")
                    && !fields.contains_key("field") && !fields.contains_key("press"),
                Some("click") if fields.contains_key("field") => fields.get("press").is_some_and(Value::is_u64)
                    && fields.get("editEpoch").is_some_and(Value::is_u64)
                    && fields.get("edit").is_none_or(Value::is_u64)
                    && fields.contains_key("edit") == fields.contains_key("value"),
                _ => ["edit", "editEpoch", "press", "field", "value"].iter().all(|name| !fields.contains_key(*name)),
            }
            && fields.get("key").is_some_and(Value::is_string)
            && ["field", "value"].iter().all(|name| fields.get(*name).is_none_or(Value::is_string))
            && ["shift", "ctrl", "alt", "meta"].iter().all(|name| fields.get(*name).is_none_or(Value::is_boolean)) => Some(kind),
        "attention" if allowed(&["kind", "token", "list", "key"])
            && fields.get("list").is_some_and(Value::is_boolean)
            && fields.get("key").is_some_and(|key| key.is_null() || key.is_string()) => Some(kind),
        "report" if versioned()
            && allowed(&["kind", "token", "version", "report"])
            && fields.get("report").is_some_and(Value::is_object) => Some(kind),
        _ => None,
    }
}

#[tauri::command]
pub(super) async fn tsumego_tool_input(app: AppHandle, input: Value) -> Result<Option<String>, String> {
    on_main(&app, move |app| {
        let kind = scoped_input(&input).ok_or("invalid tool input")?;
        let host = app.state::<Host>();
        let state = host.state.lock().unwrap();
        let tool = state.tool.as_ref().ok_or("tool window is closed")?;
        let supplied = input.get("token");
        if kind == "ready" && supplied.is_none() {
            return Ok(Some(tool.token.clone()));
        }
        if supplied.and_then(Value::as_str) != Some(tool.token.as_str()) {
            return Err("invalid tool window token".into());
        }
        if kind == "action" && (!tool.visible || state.capture.is_some()) {
            return Err("tool window is hidden".into());
        }
        relay(app, &tool.token, input).map_err(message)?;
        Ok(None)
    }).await
}

#[tauri::command]
pub(super) async fn tsumego_tool_window(app: AppHandle, token: String, request: Request) -> Result<(), String> {
    on_main(&app, move |app| {
        let window = app.get_webview_window(LABEL).ok_or("tool window is closed")?;
        {
            let host = app.state::<Host>();
            let mut state = host.state.lock().unwrap();
            let captured = state.capture.is_some();
            let tool = state.tool.as_mut().ok_or("tool window is closed")?;
            if tool.token != token { return Err("invalid tool window token".into()); }
            if let Request::Height { height } = request {
                if !(height.is_finite() && height > 0.0) { return Err("invalid height".into()); }
                tool.height = Some(height);
            } else if captured || !tool.visible || tool.minimized {
                return Err("tool window is hidden".into());
            }
            match request {
                Request::Minimize => {
                    tool.minimized = true;
                    tool.focus = false;
                }
                Request::Drag => tool.place.appearing = None,
                Request::Close | Request::Height { .. } => (),
            }
        }
        match request {
            Request::Drag => window.start_dragging().map_err(message),
            Request::Close => {
                closing(app);
                Ok(())
            }
            Request::Height { .. } => {
                #[cfg(target_os = "linux")]
                wayland::grown(app);
                sync(app).map_err(message)
            }
            Request::Minimize => {
                sync(app).map_err(message)?;
                if let Some(main) = app.get_webview_window("main") { main.set_focus().map_err(message)?; }
                relay(app, &token, json!({"kind": "minimized", "token": token})).map_err(message)
            }
        }
    }).await
}

/// The system's close and the title bar's: the main page leaves the session, or asks first. The
/// window stays as it is until then.
pub(super) fn closing(app: &AppHandle) {
    let token = app.state::<Host>().state.lock().unwrap().tool.as_ref().map(|tool| tool.token.clone());
    if let Some(token) = token {
        let _ = relay(app, &token, json!({"kind": "close", "token": token}));
    }
}

pub(super) fn destroyed(app: &AppHandle) {
    let host = app.state::<Host>();
    let mut state = host.state.lock().unwrap();
    state.tool = None;
    if let Some(closing) = state.closing.take() {
        let _ = closing.send(());
    }
}

/// The main window or this one moved, changed its size, scale or focus.
pub(super) fn changed(app: &AppHandle) {
    let _ = sync(app);
}

/// Keeps where the window is for the next session, when it closes and at exit.
pub(super) fn capture(app: &AppHandle, shared: &Shared, wb: &mut Workbench) {
    let place = app.state::<Host>().state.lock().unwrap().tool.as_ref().and_then(|tool| tool.place.to_keep());
    if let Some(Err(error)) = place.map(|place| wb.record_tsumego_panel(place)) {
        shared.log.warn(&error.message);
    }
}

pub(super) async fn suspend_for_capture(app: &AppHandle, capture: u64) -> Result<Option<WebviewWindow>, String> {
    on_main(app, move |app| {
        app.state::<Host>().state.lock().unwrap().capture = Some(capture);
        Ok(app.get_webview_window(LABEL).filter(|window| window.is_visible().unwrap_or(false)))
    }).await
}

pub(super) fn resume_after_capture(app: &AppHandle, capture: u64) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let host = handle.state::<Host>();
        let mut state = host.state.lock().unwrap();
        if state.capture == Some(capture) {
            state.capture = None;
            drop(state);
            changed(&handle);
        }
    });
}

pub(super) fn shutdown(app: &AppHandle) {
    let host = app.state::<Host>();
    let mut state = host.state.lock().unwrap();
    state.exiting = true;
    state.tool = None;
    drop(state);
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tool_has_no_workbench_commands_and_other_pages_cannot_speak_for_it() {
        assert!(allows("main", "tsumego_tool"));
        assert!(allows("main", "dispatch_command"));
        assert!(allows(LABEL, "tsumego_tool_input"));
        assert!(allows(LABEL, "tsumego_tool_window"));
        for forbidden in ["dispatch_command", "tsumego_tool", "start_tsumego_capture", "read_clipboard_text"] {
            assert!(!allows(LABEL, forbidden));
        }
        for page in ["main", "tsumego-capture-1-0", "control-panel"] {
            assert!(!allows(page, "tsumego_tool_input"));
            assert!(!allows(page, "tsumego_tool_window"));
        }
        assert!(!allows("control-panel", "tsumego_tool"));
    }

    #[test]
    fn relay_accepts_controls_but_not_paths_dispatch_or_native_status() {
        let click = json!({"kind":"action", "token":"session", "version":1, "event":"click", "key":"clear"});
        assert_eq!(scoped_input(&click), Some("action"));
        let mut draft = json!({
            "kind":"action", "token":"session", "version":1, "event":"draft", "key":"tsumego.wall", "value":"3", "edit":4, "editEpoch":2
        });
        assert_eq!(scoped_input(&draft), Some("action"));
        draft["event"] = json!("change");
        assert_eq!(scoped_input(&draft), Some("action"));
        draft["event"] = json!("click");
        draft["key"] = json!("tsumego.wall.up");
        draft["field"] = json!("tsumego.wall");
        assert_eq!(scoped_input(&draft), None);
        draft["press"] = json!(5);
        assert_eq!(scoped_input(&draft), Some("action"));
        draft["edit"] = json!("4");
        assert_eq!(scoped_input(&draft), None);
        assert_eq!(scoped_input(&json!({"kind":"ready"})), Some("ready"));
        assert_eq!(scoped_input(&json!({"kind":"attention", "token":"session", "list":true, "key":null})), Some("attention"));
        assert_eq!(scoped_input(&json!({"kind":"close", "token":"session"})), None);
        assert_eq!(scoped_input(&json!({"kind":"dispatch", "token":"session", "command":"open"})), None);
        let mut file = click;
        file["path"] = json!("/tmp/file.sgf");
        assert_eq!(scoped_input(&file), None);
    }

    #[test]
    fn only_the_local_tool_page_can_navigate() {
        let dev = Url::parse("http://127.0.0.1:1420").unwrap();
        let accepts = |url| local_page(&Url::parse(url).unwrap(), Some(&dev));
        assert!(accepts("http://127.0.0.1:1420/tsumego-tool.html"));
        assert!(!accepts("http://127.0.0.1:1421/tsumego-tool.html"));
        assert!(!accepts("http://127.0.0.1:1420/index.html"));
        assert!(!accepts("https://elsewhere.example/tsumego-tool.html"));
    }

    #[test]
    fn the_page_may_ask_only_for_its_own_windows_changes() {
        let read = |value| serde_json::from_value::<Request>(value).ok();
        assert_eq!(read(json!({"kind":"height", "height":410.5})), Some(Request::Height { height: 410.5 }));
        assert_eq!(read(json!({"kind":"minimize"})), Some(Request::Minimize));
        assert_eq!(read(json!({"kind":"restore"})), None);
        assert_eq!(read(json!({"kind":"open"})), None);
    }

    const WORK: WorkArea = WorkArea { bounds: Rect { x: 0, y: 35, w: 1400, h: 865 }, scale: 1.0 };
    const MAIN: Rect = Rect { x: 100, y: 85, w: 800, h: 650 };

    fn at(x: i32, y: i32) -> PhysicalPosition<i32> { PhysicalPosition::new(x, y) }

    fn kept(x: i32, y: i32, height: u32) -> Place {
        Place::kept(Some(WindowPlacement { x, y, width: 342, height, maximized: false }))
    }

    #[test]
    fn first_opens_right_of_the_main_window_or_inside_it_clear_of_its_window_bar() {
        assert_eq!(first_place(MAIN, &[WORK]), Some(at(900, 85)));
        assert_eq!(first_place(Rect { x: 400, w: 1000, ..MAIN }, &[WORK]), Some(at(1050, 125)), "never on its left");
        assert_eq!(first_place(Rect { x: 600, w: 1200, ..MAIN }, &[WORK]), Some(at(1050, 125)), "a main window partly off the screen");
        // The next display is scaled to 150%: its own width counts.
        let next = WorkArea { bounds: Rect { x: 1400, y: 0, w: 1200, h: 650 }, scale: 1.5 };
        let full = Rect { x: 0, y: 35, w: 1400, h: 865 };
        assert_eq!(first_place(full, &[WORK, next]), Some(at(1400, 35)));
        let mut place = Place::default();
        assert_eq!(place.settle(full, vec![WORK, next], None, 400.0), Some(Rect { x: 1400, y: 35, w: 513, h: 600 }));
    }

    #[test]
    fn stays_where_it_was_put_whatever_the_main_window_does() {
        let mut place = Place::default();
        place.settle(MAIN, vec![WORK], None, 400.0);
        place.placed = Some(at(900, 85));
        place.observe(at(40, 300));
        let moved = Rect { x: 500, y: 200, ..MAIN };
        assert_eq!(place.settle(moved, vec![WORK], Some(1.0), 400.0), Some(Rect { x: 40, y: 300, w: 342, h: 400 }));
    }

    #[test]
    fn grows_with_its_content_inside_the_work_area_and_comes_back_down() {
        let mut place = kept(40, 400, 400);
        let mut y_h = |height| place.settle(MAIN, vec![WORK], Some(1.0), height).map(|r| (r.y, r.h));
        assert_eq!(y_h(400.0), Some((400, 400)));
        assert_eq!(y_h(600.0), Some((300, 600)), "up, to end with the work area");
        assert_eq!(y_h(2000.0), Some((35, 865)), "no higher than the work area");
        assert_eq!(y_h(400.0), Some((400, 400)));
    }

    #[test]
    fn put_partly_below_the_work_area_it_stays_until_its_content_changes_and_then_ends_inside() {
        let mut place = kept(40, 300, 400);
        place.settle(MAIN, vec![WORK], Some(1.0), 400.0);
        place.observe(at(40, 700));
        let mut y_h = |height| place.settle(MAIN, vec![WORK], Some(1.0), height).map(|r| (r.y, r.h));
        assert_eq!(y_h(400.0), Some((700, 400)), "the user's place");
        assert_eq!(y_h(450.0), Some((450, 450)), "its last row in sight");
        assert_eq!(y_h(300.0), Some((600, 300)));
        assert_eq!(y_h(150.0), Some((700, 150)), "back where the user put it");
    }

    #[test]
    fn put_partly_above_the_work_area_it_stays_until_its_content_changes() {
        let mut place = kept(40, 300, 400);
        place.settle(MAIN, vec![WORK], Some(1.0), 400.0);
        place.observe(at(40, 20));
        assert_eq!(place.settle(MAIN, vec![WORK], Some(1.0), 400.0).map(|r| r.y), Some(20));
        assert_eq!(place.settle(MAIN, vec![WORK], Some(1.0), 450.0).map(|r| r.y), Some(35));
    }

    #[test]
    fn opened_again_or_on_a_changed_screen_it_ends_inside_the_work_area() {
        assert_eq!(kept(40, 700, 400).settle(MAIN, vec![WORK], None, 400.0).map(|r| r.y), Some(500), "opened again");
        // The display on the left and above, made lower.
        let left = |h| WorkArea { bounds: Rect { x: -1400, y: -900, w: 1400, h }, scale: 1.0 };
        let mut place = kept(-1000, -600, 400);
        assert_eq!(place.settle(MAIN, vec![left(900), WORK], None, 400.0).map(Rect::position), Some(at(-1000, -600)));
        assert_eq!(place.settle(MAIN, vec![left(600), WORK], Some(1.0), 400.0).map(Rect::position), Some(at(-1000, -700)));
        assert_eq!(place.settle(MAIN, vec![left(900), WORK], Some(1.0), 400.0).map(Rect::position), Some(at(-1000, -600)));
    }

    #[test]
    fn a_position_no_display_reaches_any_more_counts_as_a_first_opening() {
        let second = WorkArea { bounds: Rect { x: 1400, y: 0, w: 1200, h: 900 }, scale: 1.0 };
        let mut place = kept(2000, 100, 400);
        assert_eq!(place.settle(MAIN, vec![WORK, second], None, 400.0).map(Rect::position), Some(at(2000, 100)));
        assert_eq!(place.settle(MAIN, vec![WORK], None, 400.0).map(Rect::position), Some(at(900, 85)), "its display was taken away");
        assert_eq!(kept(100, 5000, 400).settle(MAIN, vec![WORK], None, 400.0).map(Rect::position), Some(at(900, 85)));
        assert_eq!(kept(1370, 100, 400).settle(MAIN, vec![WORK], None, 400.0).map(Rect::position), Some(at(900, 85)), "only a sliver shows");
    }

    #[test]
    fn a_move_still_under_way_is_not_taken_for_the_users() {
        let mut place = kept(40, 400, 400);
        place.settle(MAIN, vec![WORK], Some(1.0), 600.0);
        (place.moving_from, place.placed) = (Some(at(40, 400)), Some(at(40, 300)));
        place.observe(at(40, 400));
        place.observe(at(40, 300));
        assert_eq!(place.settle(MAIN, vec![WORK], Some(1.0), 400.0).map(|r| r.y), Some(400));
    }

    #[test]
    fn a_window_reported_elsewhere_as_it_appears_goes_where_it_belongs() {
        let mut place = kept(40, 400, 400);
        place.settle(MAIN, vec![WORK], None, 400.0);
        (place.placed, place.appearing) = (Some(at(40, 400)), Some(Instant::now()));
        place.observe(at(0, 0));
        assert_eq!(place.settle(MAIN, vec![WORK], Some(1.0), 400.0).map(Rect::position), Some(at(40, 400)));
        place.observe(at(40, 400));
        place.observe(at(90, 300));
        assert_eq!(place.settle(MAIN, vec![WORK], Some(1.0), 400.0).map(Rect::position), Some(at(90, 300)), "then the user moves it");
    }
}
