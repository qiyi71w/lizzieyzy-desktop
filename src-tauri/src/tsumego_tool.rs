//! The workbench-owned solver tool window. The page owns no workbench operations: it can
//! report scoped input to the main page or ask the window manager to begin a drag.

use std::sync::Mutex;

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub(super) const LABEL: &str = "tsumego-tool";
const PAGE: &str = "tsumego-tool.html";
const WIDTH: f64 = 342.0;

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
}

struct Tool {
    token: String,
    visible: bool,
    docked: bool,
    detached: Option<PhysicalPosition<i32>>,
    #[cfg(target_os = "macos")]
    owner_position: Option<PhysicalPosition<i32>>,
}

impl Tool {
    fn new(token: String) -> Self {
        Self {
            token,
            visible: false,
            docked: true,
            detached: None,
            #[cfg(target_os = "macos")]
            owner_position: None,
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Action {
    Open,
    Show,
    Hide,
    Close,
    Dock,
    Detach,
    Focus,
}

/// All local pages normally share app commands. Restrict both ends here, before the command
/// dispatcher can deserialize or run any unrelated command on the tool page. Plugin commands
/// are independently checked by Tauri against the page's capability.
fn allows(label: &str, command: &str) -> bool {
    match command {
        "tsumego_tool" => label == "main",
        "tsumego_tool_input" | "tsumego_tool_drag" => label == LABEL,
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

#[derive(Clone, Copy)]
struct WorkArea {
    bounds: Rect,
    width: i64,
}

impl WorkArea {
    fn fit(self, main_height: i64, x: i64, y: i64) -> Rect {
        let w = self.width.min(self.bounds.w);
        let h = main_height.min(self.bounds.h).max(1);
        Rect { x: x.clamp(self.bounds.x, self.bounds.right() - w), y: y.clamp(self.bounds.y, self.bounds.bottom() - h), w, h }
    }
}

fn placement(main: Rect, areas: &[WorkArea], detached: Option<PhysicalPosition<i32>>) -> Option<Rect> {
    if let Some(position) = detached {
        let (x, y) = (i64::from(position.x), i64::from(position.y));
        let area = areas.iter().min_by_key(|area| area.bounds.distance(x, y))?;
        return Some(area.fit(main.h, x, y));
    }

    // Either side can be on a different display. Require vertical proximity and enough actual
    // work-area width at the chosen display's scale, in right/left preference order.
    for right in [true, false] {
        let side = |area: &WorkArea| if right { main.right() } else { main.x - area.width };
        if let Some(area) = areas.iter().filter(|area| {
            let x = side(area);
            area.bounds.overlap_y(main) > 0 && x >= area.bounds.x && x + area.width <= area.bounds.right()
        }).max_by_key(|area| area.bounds.overlap_y(main)) {
            return Some(area.fit(main.h, side(area), main.y));
        }
    }

    // No side fits: float over the owner's right edge, still tracking the owner when it moves.
    let area = areas.iter().max_by_key(|area| (area.bounds.overlap(main), -area.bounds.distance(main.x, main.y)))?;
    Some(area.fit(main.h, main.right() - area.width, main.y))
}

fn fit(main: &WebviewWindow, window: &WebviewWindow, detached: Option<PhysicalPosition<i32>>) -> tauri::Result<()> {
    let main_rect = Rect::new(main.outer_position()?, main.outer_size()?);
    let areas: Vec<_> = main.available_monitors()?.iter().filter_map(|monitor| {
        let work = monitor.work_area();
        (work.size.width > 0 && work.size.height > 0).then(|| WorkArea {
            bounds: Rect::new(work.position, work.size),
            width: (WIDTH * monitor.scale_factor()).round() as i64,
        })
    }).collect();
    if let Some(bounds) = placement(main_rect, &areas, detached) {
        let position = bounds.position();
        let size = PhysicalSize::new(bounds.w as u32, bounds.h as u32);
        if window.outer_position()? != position {
            window.set_position(position)?;
        }
        if window.inner_size()? != size {
            window.set_size(size)?;
        }
    }
    Ok(())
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
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .disable_drag_drop_handler()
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

/// Reconcile actual visibility with user intent, owner visibility and capture. Calls run on the
/// UI thread, so a close or a newer capture cannot race and reveal an obsolete window.
fn sync(app: &AppHandle) -> tauri::Result<()> {
    let (Some(main), Some(window)) = (app.get_webview_window("main"), app.get_webview_window(LABEL)) else {
        return Ok(());
    };
    let (wanted, detached) = {
        let host = app.state::<Host>();
        let mut state = host.state.lock().unwrap();
        let available = !state.exiting && state.capture.is_none();
        let Some(tool) = state.tool.as_mut() else { return Ok(()); };
        #[cfg(target_os = "macos")]
        { tool.owner_position = main.outer_position().ok(); }
        (available && tool.visible, if tool.docked { None } else { tool.detached })
    };
    let wanted = wanted && main.is_visible()? && !main.is_minimized()?;
    let visible = window.is_visible()?;
    if wanted {
        fit(&main, &window, detached)?;
        if !visible {
            show(&main, &window)?;
        }
    } else if visible {
        window.hide()?;
    }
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
pub(super) async fn tsumego_tool(app: AppHandle, action: Action, title: String, nonce: Option<String>) -> Result<bool, String> {
    let host = app.state::<Host>();
    let _serial = host.actions.lock().await;
    if let Action::Close = action {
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
        return Ok(true);
    }
    if let Action::Open = action {
        let nonce = nonce.filter(|token| valid_token(token)).ok_or("invalid tool window nonce")?;
        let token = nonce.clone();
        let create_window = on_main(&app, move |app| {
            let host = app.state::<Host>();
            let mut state = host.state.lock().unwrap();
            if state.exiting {
                return Err("workbench is exiting".into());
            }
            if let Some(tool) = &state.tool {
                return if tool.token == token { Ok(false) } else { Err("close the previous tool window first".into()) };
            }
            state.tool = Some(Tool::new(token));
            Ok(true)
        }).await?;
        if create_window {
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
                    Ok(_) => Ok(true),
                    Err(error) => {
                        state.tool = None;
                        Err(error)
                    }
                }
            }).await;
        }
        return on_main(&app, move |app| {
            let window = app.get_webview_window(LABEL).ok_or("tool window is closed")?;
            window.set_title(&title).map_err(message)?;
            Ok(app.state::<Host>().state.lock().unwrap().tool.as_ref().is_none_or(|tool| tool.docked))
        }).await;
    }

    on_main(&app, move |app| {
        let window = app.get_webview_window(LABEL);
        let host = app.state::<Host>();
        let Some(window) = window else { return Ok(true); };
        let docked = {
            let mut state = host.state.lock().unwrap();
            let Some(tool) = state.tool.as_mut() else { return Ok(true); };
            match action {
                Action::Show => tool.visible = true,
                Action::Hide => tool.visible = false,
                Action::Dock => tool.docked = true,
                Action::Detach if tool.docked => {
                    if tool.detached.is_none() {
                        tool.detached = Some(window.outer_position().map_err(message)?);
                    }
                    tool.docked = false;
                }
                _ => (),
            }
            tool.docked
        };
        sync(app).map_err(message)?;
        if matches!(action, Action::Focus) && window.is_visible().map_err(message)? {
            window.set_focus().map_err(message)?;
        }
        Ok(docked)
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
            && allowed(&["kind", "token", "version", "event", "key", "field", "value", "shift", "ctrl", "alt", "meta"])
            && matches!(fields.get("event").and_then(Value::as_str), Some("click" | "change" | "draft" | "key"))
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
pub(super) async fn tsumego_tool_drag(app: AppHandle) -> Result<(), String> {
    on_main(&app, |app| {
        let window = app.get_webview_window(LABEL).ok_or("tool window is closed")?;
        let position = window.outer_position().map_err(message)?;
        let notification = {
            let host = app.state::<Host>();
            let mut state = host.state.lock().unwrap();
            if state.capture.is_some() { return Err("the tool window is hidden for capture".into()); }
            let tool = state.tool.as_mut().filter(|tool| tool.visible).ok_or("tool window is hidden")?;
            if tool.docked {
                tool.docked = false;
                tool.detached = Some(position);
                Some(tool.token.clone())
            } else {
                None
            }
        };
        if let Some(token) = notification {
            relay(app, &token, json!({"kind": "detached", "token": token})).map_err(message)?;
        }
        window.start_dragging().map_err(message)
    }).await
}

pub(super) fn closing(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else { return; };
    let token = {
        let host = app.state::<Host>();
        let mut state = host.state.lock().unwrap();
        let Some(tool) = state.tool.as_mut() else { return; };
        tool.visible = false;
        tool.token.clone()
    };
    let _ = window.hide();
    let _ = relay(app, &token, json!({"kind": "close", "token": token}));
}

pub(super) fn destroyed(app: &AppHandle) {
    let host = app.state::<Host>();
    let mut state = host.state.lock().unwrap();
    state.tool = None;
    if let Some(closing) = state.closing.take() {
        let _ = closing.send(());
    }
}

pub(super) fn owner_changed(app: &AppHandle) {
    let _ = sync(app);
}

pub(super) fn moved(app: &AppHandle, position: PhysicalPosition<i32>) {
    let host = app.state::<Host>();
    let mut state = host.state.lock().unwrap();
    if state.capture.is_some() { return; }
    let Some(tool) = state.tool.as_mut().filter(|tool| !tool.docked && tool.visible) else { return; };
    // AppKit also sends a child move when its owner moves. Keep the detached origin rather than
    // recording that automatic displacement; sync uses the saved origin to undo it.
    #[cfg(target_os = "macos")]
    if let Some(main) = app.get_webview_window("main") {
        if main.outer_position().ok() != tool.owner_position {
            drop(state);
            owner_changed(app);
            return;
        }
        if let Some(window) = app.get_webview_window(LABEL) {
            tool.detached = window.outer_position().ok().or(tool.detached);
        }
        let _ = position;
        return;
    }
    tool.detached = Some(position);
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
            owner_changed(&handle);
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
        assert!(allows(LABEL, "tsumego_tool_drag"));
        for forbidden in ["dispatch_command", "tsumego_tool", "start_tsumego_capture", "read_clipboard_text"] {
            assert!(!allows(LABEL, forbidden));
        }
        for page in ["main", "tsumego-capture-1-0", "control-panel"] {
            assert!(!allows(page, "tsumego_tool_input"));
            assert!(!allows(page, "tsumego_tool_drag"));
        }
        assert!(!allows("control-panel", "tsumego_tool"));
    }

    #[test]
    fn relay_accepts_controls_but_not_paths_dispatch_or_native_status() {
        let click = json!({"kind":"action", "token":"session", "version":1, "event":"click", "key":"dock"});
        assert_eq!(scoped_input(&click), Some("action"));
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

    const WORK: WorkArea = WorkArea { bounds: Rect { x: 0, y: 35, w: 1400, h: 865 }, width: 342 };

    #[test]
    fn docks_right_then_left_then_over_owner_without_moving_it() {
        let main = Rect { x: 100, y: 85, w: 800, h: 650 };
        assert_eq!(placement(main, &[WORK], None).unwrap().position(), PhysicalPosition::new(900, 85));
        let main = Rect { x: 400, w: 1000, ..main };
        assert_eq!(placement(main, &[WORK], None).unwrap().position(), PhysicalPosition::new(58, 85));
        let main = Rect { x: 0, w: 1400, ..main };
        assert_eq!(placement(main, &[WORK], None).unwrap().position(), PhysicalPosition::new(1058, 85));
    }

    #[test]
    fn adjacent_display_uses_its_own_width_and_clamps_detached_origin() {
        let left = WorkArea { bounds: Rect { x: -1200, y: 100, w: 1200, h: 650 }, width: 513 };
        let main = Rect { x: 0, y: 35, w: 1400, h: 865 };
        let attached = placement(main, &[WORK, left], None).unwrap();
        assert_eq!(attached, Rect { x: -513, y: 100, w: 513, h: 650 });
        let detached = placement(main, &[WORK], Some(PhysicalPosition::new(-120, 10))).unwrap();
        assert_eq!(detached, Rect { x: 0, y: 35, w: 342, h: 865 });
    }
}
