//! Acceptance control channel, compiled only with the `acceptance` feature and started only when
//! `LIZZIEYZY_TAURI_ACCEPTANCE_PORT` is set. Loopback, newline-delimited JSON:
//!
//! - `{"command": <Command>}` → `{"result": <CommandResult>}` or `{"error": <ApiError>}`; the
//!   same [`crate::dispatch`] the UI uses. With `"document": <id>` the command is sent for that
//!   record, as the page sends its own; one that did nothing because another record is open is
//!   answered `{"result": {"type": "Unchanged"}, "other_record": true}`.
//! - `{"query": "view"}` → `{"view": <WorkbenchView>}` (full view).
//! - `{"query": "ui"}` → `{"ui": <object>}`: the page's own report of focus, title, dialogs and
//!   visible text, collected through the `acceptance-probe` event. With `"window": <label>` only
//!   that window reports, through the `acceptance-window-probe` event (抓取死活题's overlays).
//!   Every report carries `pageErrors`: `{uncaught, rejectedInvokes, recent}`, how many uncaught
//!   exceptions and unhandled rejections the reporting page had and how many of its command calls
//!   the core refused since it loaded, with the last few (see [`page_errors`]).
//! - `{"query": "windows"}` → `{"windows": [{label, visible, focused, position, size}]}`: every
//!   open webview window, placed in physical pixels.
//! - `{"fault": "float_hide" | "layout_place", "enabled": <bool>}` → the same object: while
//!   enabled, hiding the 棋盘同步工具 float board fails as a native hide error would, or placing
//!   the windows of a layout that restores them fails as a refused native placement would.
//! - `{"fault": "window_capture", "enabled": <bool>}` → the same object: while enabled, 布局设置's
//!   使用当前窗口位置 answers 3 s late, as a slow window system would (the page is told through
//!   the `acceptance-window-capture` event).
//! - `{"fault": "view_hold", "enabled": <bool>, "window": <label>}` → the same object: while
//!   enabled, the window `window` (the main one when left out; `independent-main` for 浮动主棋盘)
//!   keeps what it is handed, views or scenes, and takes them in order once disabled, as a page
//!   slower than the core would (the window is told through the `acceptance-view-hold` event).
//! - `{"fault": "displays", "displays": [{x, y, width, height, scale}] | null}` → the same object:
//!   抓取死活题 takes these displays (physical pixels) for the system's, its overlays placed on
//!   them instead of made full screen, until `null` clears them.
//! - `{"fault": "overlay_hold", "enabled": <bool>}` → the same object: while enabled, 抓取死活题
//!   opens its first overlay and holds back the others until disabled, as a window system slow to
//!   create windows would.
//!
//! When `LIZZIEYZY_TAURI_READBOARD_WIRE` names a file, board synchronization traffic is
//! recorded as `<epoch ms>\t<helper>\t<direction>\t<category>\t<bytes>`, one row per event.
//! `LIZZIEYZY_TAURI_READBOARD_KIND` (`native` or `simplified`) chooses the tool this run offers
//! (`crate::readboard::kind`).

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lizzie_core::api::Command;
use lizzie_core::readboard::{HelperExit, HelperHost, HelperId, HelperInput, HelperLaunch};
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::State;

static WIRE: LazyLock<Option<Mutex<File>>> = LazyLock::new(|| {
    let path = std::env::var_os("LIZZIEYZY_TAURI_READBOARD_WIRE")?;
    OpenOptions::new().create(true).append(true).open(path).ok().map(Mutex::new)
});

fn wire(helper: HelperId, direction: &'static str, category: &'static str, bytes: usize) {
    let Some(file) = WIRE.as_ref() else { return };
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let _ = writeln!(file.lock().unwrap(), "{ms}\t{helper}\t{direction}\t{category}\t{bytes}");
}

/// A helper's output as it reaches the workbench.
pub fn wire_input(helper: HelperId, input: &HelperInput) {
    use lizzie_core::readboard::protocol::{parse_line, Inbound};
    if WIRE.is_none() { return; }
    match input {
        HelperInput::Line(line) => {
            let category = match parse_line(line) {
                Inbound::Start(_) => "start",
                Inbound::Sync | Inbound::BothSync | Inbound::YikeSyncStart => "sync",
                Inbound::Row(_) => "row",
                Inbound::End => "end",
                Inbound::Other => "unknown",
                _ => "control",
            };
            wire(helper, "IN", category, line.len());
        }
        HelperInput::Ended { error } => wire(helper, "END", if error.is_some() { "failed" } else { "closed" }, 0),
    }
}

/// A stopped helper's process exit, and how it ended, as it reaches the workbench.
pub fn wire_exit(helper: HelperId, exit: &HelperExit) {
    let category = match exit {
        HelperExit::Success => "success",
        HelperExit::Failed(_) => "failed",
        HelperExit::Killed => "killed",
    };
    wire(helper, "EXIT", category, 0);
}

/// The helper host with its writes, launches and stops in the transcript.
pub struct WireHost<H>(pub H);

impl<H: HelperHost> HelperHost for WireHost<H> {
    fn launch(&mut self, helper: HelperId, spec: &HelperLaunch) -> io::Result<()> {
        wire(helper, "LAUNCH", "start", 0);
        self.0.launch(helper, spec)
    }

    fn send(&mut self, helper: HelperId, line: &str) -> io::Result<()> {
        wire(helper, "OUT", "control", line.len());
        self.0.send(helper, line)
    }

    fn stop(&mut self, helper: HelperId) -> bool {
        wire(helper, "STOP", "stop", 0);
        self.0.stop(helper)
    }
}

static UI_REPLY: Mutex<Option<mpsc::Sender<Value>>> = Mutex::new(None);

static FAIL_FLOAT_HIDE: AtomicBool = AtomicBool::new(false);
static FAIL_LAYOUT_PLACE: AtomicBool = AtomicBool::new(false);

/// Whether the `float_hide` fault is enabled.
pub fn float_hide_fails() -> bool {
    FAIL_FLOAT_HIDE.load(Ordering::Relaxed)
}

/// Whether the `layout_place` fault is enabled.
pub fn layout_place_fails() -> bool {
    FAIL_LAYOUT_PLACE.load(Ordering::Relaxed)
}

#[derive(Deserialize)]
struct Request {
    command: Option<Command>,
    document: Option<u64>,
    query: Option<String>,
    fault: Option<String>,
    enabled: Option<bool>,
    window: Option<String>,
    displays: Option<Vec<crate::screen::Display>>,
}

/// Counts each page's uncaught exceptions, unhandled rejections and refused command calls, and
/// adds them to the page's `ui` report with the open dialogs' labelled choices and how the page
/// is styled (`acceptance_page.js`, injected into every webview before the page's own scripts).
pub fn page_errors() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("acceptance-page-errors")
        .js_init_script(include_str!("acceptance_page.js"))
        .on_window_ready(|window| {
            if FRAMES.is_some() {
                frame_event(&window, None);
            }
        })
        .on_page_load(|view, payload| {
            if FRAMES.is_some() && view.label() != crate::yike_browser::PAGE && view.label() != crate::tsumego_tool::LABEL
                && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished)
            {
                let _ = view.eval(include_str!("acceptance_frame.js"));
            }
        })
        .build()
}

// A dedicated acceptance journal includes pre-main windows and windows already closed
// at the next channel request. The native event is independent of the page and builder.
static FRAMES: LazyLock<Option<Mutex<File>>> = LazyLock::new(|| {
    let path = std::env::var_os("LIZZIEYZY_TAURI_FRAMES")?;
    Some(Mutex::new(OpenOptions::new().create(true).append(true).open(path).expect("frame journal")))
});

fn frame_event(window: &tauri::Window, page: Option<&Value>) {
    let Some(log) = FRAMES.as_ref() else { return };
    let label = window.label();
    let mut event = json!({
        "label": label,
        "frame": crate::window_frame::policy(label, cfg!(target_os = "macos")),
    });
    if let Some(page) = page {
        let controls = |key: &str| page[key].as_array().map(|keys| keys.iter().map(|key| {
            key.as_str().filter(|key| matches!(*key, "window.minimize" | "window.maximize" | "window.close"
                | "tsumego.close" | "tsumego.minimize"))
        }).collect::<Vec<_>>());
        event["page"] = json!({
            "bars": page["bars"].as_u64(), "barHeight": page["barHeight"].as_f64(),
            "maximize": page["maximize"].as_bool(), "edges": page["edges"].as_bool(),
            "leading": controls("leading"), "trailing": controls("trailing"),
        });
        event["decorated"] = json!(window.is_decorated().ok());
        event["resizable"] = json!(window.is_resizable().ok());
        let layout = crate::window_button_layout();
        let sides = layout.split(':').take(2).map(|side| side.split(',').map(str::trim)
            .filter(|name| matches!(*name, "minimize" | "maximize" | "close"))
            .collect::<Vec<_>>().join(",")).collect::<Vec<_>>();
        event["layout"] = json!(sides.join(":"));
        // tao's GTK is_maximizable always returns true, including for fixed windows.
        #[cfg(not(target_os = "linux"))]
        { event["maximizable"] = json!(window.is_maximizable().ok()); }
        #[cfg(target_os = "macos")]
        { event["overlay"] = json!(overlay(window)); }
    }
    writeln!(log.lock().unwrap(), "{event}").expect("write frame report");
}
/// Called after the fitted panel publishes a measured height. Never grant it a report command.
pub(crate) fn panel_frame(panel: &tauri::WebviewWindow) {
    if FRAMES.is_none() { return; }
    let webview: &tauri::Webview = panel.as_ref();
    let window = webview.window();
    let _ = panel.eval_with_callback(include_str!("acceptance_frame.js"), move |value| {
        if let Ok(page) = serde_json::from_str::<Value>(&value) {
            frame_event(&window, Some(&page));
        }
    });
}


#[cfg(target_os = "macos")]
fn overlay(window: &tauri::Window) -> Option<bool> {
    use objc2_app_kit::{NSWindow, NSWindowStyleMask, NSWindowTitleVisibility};
    // SAFETY: synchronous command on the main thread, with the calling window live.
    let native = unsafe { &*window.ns_window().ok()?.cast::<NSWindow>() };
    Some(native.styleMask().contains(NSWindowStyleMask::FullSizeContentView)
        && native.titlebarAppearsTransparent() && native.titleVisibility() == NSWindowTitleVisibility::Hidden)
}

#[tauri::command]
pub fn acceptance_ui_report(webview: tauri::Webview, report: Value) {
    if let Some(page) = report.get("frameProbe") {
        frame_event(&webview.window(), Some(page));
        return;
    }
    if let Some(tx) = UI_REPLY.lock().unwrap().take() {
        let _ = tx.send(report);
    }
}

fn handle(app: &AppHandle, line: &str) -> Value {
    let req: Request = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(_) => return json!({ "error": { "kind": "InvalidArgument", "message": "Invalid command or query." } }),
    };
    let shared = app.state::<State>().inner().clone();
    if let Some(command) = req.command {
        let result = tauri::async_runtime::block_on(crate::dispatch(app.clone(), shared, command, req.document, None));
        return match result {
            Ok(r) if r.other_record => json!({ "result": r.result, "other_record": true }),
            Ok(r) => json!({ "result": r.result }),
            Err(e) => json!({ "error": e }),
        };
    }
    if let (Some(fault @ ("float_hide" | "layout_place")), Some(enabled)) = (req.fault.as_deref(), req.enabled) {
        let flag = if fault == "float_hide" { &FAIL_FLOAT_HIDE } else { &FAIL_LAYOUT_PLACE };
        flag.store(enabled, Ordering::Relaxed);
        return json!({ "fault": fault, "enabled": enabled });
    }
    if let (Some(fault @ "window_capture"), Some(enabled)) = (req.fault.as_deref(), req.enabled) {
        let _ = app.emit_to("main", "acceptance-window-capture", enabled);
        return json!({ "fault": fault, "enabled": enabled });
    }
    if let (Some(fault @ "view_hold"), Some(enabled)) = (req.fault.as_deref(), req.enabled) {
        let window = req.window.as_deref().unwrap_or("main");
        let _ = app.emit_to(window, "acceptance-view-hold", enabled);
        return json!({ "fault": fault, "enabled": enabled, "window": window });
    }
    if req.fault.as_deref() == Some("displays") {
        let displays = req.displays;
        let shown = json!({ "fault": "displays", "displays": displays.as_ref().map(|d| d.len()) });
        crate::tsumego_capture::stand_in_displays(displays);
        return shown;
    }
    if let (Some(fault @ "overlay_hold"), Some(enabled)) = (req.fault.as_deref(), req.enabled) {
        crate::tsumego_capture::hold_overlays(enabled);
        return json!({ "fault": fault, "enabled": enabled });
    }
    match req.query.as_deref() {
        Some("view") => json!({ "view": shared.workbench.lock().unwrap().inspect() }),
        Some("ui") => {
            let (tx, rx) = mpsc::channel();
            *UI_REPLY.lock().unwrap() = Some(tx);
            let _ = match req.window.as_deref() {
                Some(window) => app.emit_to(window, "acceptance-window-probe", ()),
                None => app.emit("acceptance-probe", ()),
            };
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(report) => json!({ "ui": report }),
                Err(_) => json!({ "error": { "kind": "Unavailable", "message": "no UI report" } }),
            }
        }
        Some("windows") => {
            let (tx, rx) = mpsc::channel();
            let _ = app.run_on_main_thread(move || { let _ = tx.send(crate::window_button_layout()); });
            let layout = rx.recv_timeout(Duration::from_secs(2)).ok();
            let windows: Vec<Value> = app
                .windows()
                .into_iter()
                .map(|(label, w)| {
                    json!({
                        "label": label,
                        "visible": w.is_visible().ok(),
                        "focused": w.is_focused().ok(),
                        "maximized": w.is_maximized().ok(),
                        "decorated": w.is_decorated().ok(),
                        "resizable": w.is_resizable().ok(),
                        "layout": layout,
                        "frame": super::window_frame::policy(&label, cfg!(target_os = "macos")),
                        "position": w.outer_position().ok().map(|p| [p.x, p.y]),
                        "size": w.inner_size().ok().map(|s| [s.width, s.height]),
                    })
                })
                .collect();
            json!({ "windows": windows })
        }
        _ => json!({ "error": { "kind": "InvalidArgument", "message": "expected command or query" } }),
    }
}

pub fn start(app: AppHandle, shared: State) {
    let Ok(port) = std::env::var("LIZZIEYZY_TAURI_ACCEPTANCE_PORT") else {
        return;
    };
    let listener = match TcpListener::bind(("127.0.0.1", port.parse::<u16>().unwrap_or(0))) {
        Ok(l) => l,
        Err(_) => {
            shared.log.warn(lizzie_core::diagnostics::journal::Notice::AcceptanceFailed);
            return;
        }
    };
    shared.log.info(lizzie_core::diagnostics::journal::Notice::AcceptanceStarted);
    std::thread::spawn(move || {
        // The page's `ui` report searches the function catalog, whose index is built on first use.
        // In an unoptimised build that takes a good part of the report's 5 s on a busy machine, so
        // it is built here, before the first request is served.
        lizzie_core::function_search::categories();
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            std::thread::spawn(move || {
                let Ok(reader_stream) = stream.try_clone() else { return };
                let mut writer = stream;
                for line in BufReader::new(reader_stream).lines() {
                    let Ok(line) = line else { break };
                    if line.trim().is_empty() {
                        continue;
                    }
                    let reply = handle(&app, &line);
                    if writeln!(writer, "{reply}").is_err() {
                        break;
                    }
                }
            });
        }
    });
}
