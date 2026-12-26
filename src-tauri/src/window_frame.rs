//! Native half of the product bar. Classification describes the window, not the calling page's
//! authority. In particular the web viewer's window and its remote page are different things.
use super::{big_winrate, control_panel, floatboard, gtp_console, independent, online_kifu,
    portable_start, tsumego_capture, tsumego_tool, yike_browser, BATCH_WINDOW, HAWKEYE_SUB_WINDOW,
    HAWKEYE_WINDOW, SUGGESTIONS_SUB_WINDOW, SUGGESTIONS_WINDOW};
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder, Wry};

#[derive(serde::Serialize)]
pub(super) struct Frame {
    product_bar: bool,
    overlay: bool,
    scalable: bool,
}

pub(super) fn policy(label: &str, mac: bool) -> Option<Frame> {
    let (product_bar, scalable) = match label {
        "main" | online_kifu::WINDOW | yike_browser::BROWSER | "commentary" | HAWKEYE_WINDOW
        | HAWKEYE_SUB_WINDOW | SUGGESTIONS_WINDOW | SUGGESTIONS_SUB_WINDOW | gtp_console::LABEL
        | control_panel::LABEL | big_winrate::LABEL => (true, true),
        BATCH_WINDOW | portable_start::LABEL => (true, false),
        // The fitted panel has its own buttons, including on macOS.
        tsumego_tool::LABEL => return Some(Frame { product_bar: true, overlay: false, scalable: false }),
        independent::MAIN | independent::SUB => (false, true),
        floatboard::LABEL => (false, false),
        _ if capture_label(label) => (false, false),
        _ => return None,
    };
    Some(Frame { product_bar, overlay: product_bar && mac, scalable })
}
fn capture_label(label: &str) -> bool {
    label.strip_prefix(tsumego_capture::WINDOW_PREFIX)
        .and_then(|id| id.split_once('-'))
        .is_some_and(|(capture, place)| capture.parse::<u64>().is_ok() && place.parse::<usize>().is_ok())
}


/// Only local single-page windows using the scoped controls. The general window plugin's
/// commands accept a target label, so granting those to another page would also grant access
/// to other windows. This command has no target argument.
fn authorized(label: &str) -> bool {
    matches!(label,
        gtp_console::LABEL
        | BATCH_WINDOW | portable_start::LABEL
        | SUGGESTIONS_WINDOW | SUGGESTIONS_SUB_WINDOW | control_panel::LABEL | big_winrate::LABEL
    )
}

fn tool_frame(label: &str) -> Result<Frame, String> {
    policy(label, cfg!(target_os = "macos"))
        .filter(|frame| frame.product_bar && authorized(label))
        .ok_or_else(|| format!("no product bar access for {label}"))
}

pub(super) fn builder<'a>(app: &'a AppHandle, label: &str, page: &str)
    -> tauri::Result<WebviewWindowBuilder<'a, Wry, AppHandle>>
{
    apply(WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into())), label)
}

#[cfg(target_os = "linux")]
static WAYLAND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Read GDK's chosen backend on the GTK thread, before opening any tools.
#[cfg(target_os = "linux")]
pub(super) fn init_display() {
    use gtk::prelude::*;
    WAYLAND.get_or_init(|| gtk::gdk::Display::default()
        .is_some_and(|display| display.type_().name() == "GdkWaylandDisplay"));
}

/// GTK can include the temporary title bar in the first mapped size. Map
/// resizable tools after removing it, then restore their position on X11.
pub(super) fn open_at(
    builder: WebviewWindowBuilder<'_, Wry, AppHandle>,
    position: Option<tauri::Position>,
) -> tauri::Result<tauri::WebviewWindow> {
    #[cfg(target_os = "linux")]
    {
        let window = builder.visible(false).build()?;
        window.show()?;
        if let Some(at) = position {
            let _ = window.set_position(at);
        }
        Ok(window)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = position;
        builder.build()
    }
}

/// Fixed tools keep the builder's placement except on native Wayland.
pub(super) fn open(builder: WebviewWindowBuilder<'_, Wry, AppHandle>) -> tauri::Result<tauri::WebviewWindow> {
    #[cfg(target_os = "linux")]
    let builder = if WAYLAND.get() == Some(&true) { builder.visible(false) } else { builder };
    let window = builder.build()?;
    #[cfg(target_os = "linux")]
    if WAYLAND.get() == Some(&true) { window.show()?; }
    Ok(window)
}

fn classified(label: &str) -> tauri::Result<Frame> {
    policy(label, cfg!(target_os = "macos"))
        .ok_or_else(|| std::io::Error::other(format!("unclassified window: {label}")).into())
}

pub(super) fn apply<'a>(builder: WebviewWindowBuilder<'a, Wry, AppHandle>, label: &str)
    -> tauri::Result<WebviewWindowBuilder<'a, Wry, AppHandle>>
{
    let frame = classified(label)?;
    // The panel fits one height at a time on GTK. It has no user resize controls.
    let fitted = label == tsumego_tool::LABEL && cfg!(target_os = "linux");
    let builder = builder.decorations(frame.overlay).resizable(frame.scalable || fitted);
    let builder = if frame.product_bar { builder.maximizable(frame.scalable) } else { builder };
    #[cfg(target_os = "macos")]
    let builder = if frame.overlay {
        builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true)
    } else { builder };
    Ok(builder)
}

/// A single native window containing the local toolbar and an isolated remote webview.
pub(super) fn browser(app: &AppHandle) -> tauri::Result<tauri::window::WindowBuilder<'_, Wry, AppHandle>> {
    let frame = classified(yike_browser::BROWSER)?;
    let builder = tauri::window::WindowBuilder::new(app, yike_browser::BROWSER)
        .decorations(frame.overlay).resizable(frame.scalable).maximizable(frame.scalable);
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
    Ok(builder)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Action {
    State,
    Drag,
    Minimize,
    Maximize,
    Close,
    Resize(String),
    #[cfg(windows)]
    Caption([u32; 4]),
}

impl Frame {
    fn allows(&self, action: &Action) -> bool {
        self.product_bar && match action {
            #[cfg(windows)]
            Action::Caption(_) => self.scalable,
            Action::Maximize => self.scalable,
            Action::Resize(_) => self.scalable && !self.overlay,
            Action::State | Action::Drag | Action::Minimize | Action::Close => true,
        }
    }
}

#[derive(serde::Serialize)]
pub(super) struct BarState {
    scalable: bool,
    maximized: bool,
    fullscreen: bool,
}

#[tauri::command]
pub(super) async fn product_bar(webview: tauri::Webview, action: Action) -> Result<Option<BarState>, String> {
    let window = webview.window();
    if webview.label() != window.label() {
        return Err("product bar requires a single-page window".into());
    }
    let frame = tool_frame(window.label())?;
    if !frame.allows(&action) {
        return Err(format!("unsupported window operation for {}", window.label()));
    }
    let run = || -> tauri::Result<Option<BarState>> {
        match action {
            #[cfg(windows)]
            Action::Caption(colors) if window.label() == gtp_console::LABEL => {
                crate::window_frame_snap::install(&webview, colors)?;
            }
            #[cfg(windows)]
            Action::Caption(_) => (),
            Action::State => return Ok(Some(BarState {
                scalable: frame.scalable,
                maximized: window.is_maximized()?,
                fullscreen: window.is_fullscreen()?,
            })),
            Action::Drag => window.start_dragging()?,
            Action::Minimize => window.minimize()?,
            Action::Maximize if window.is_maximized()? => window.unmaximize()?,
            Action::Maximize => window.maximize()?,
            Action::Close => window.close()?,
            Action::Resize(edge) => window.start_resize_dragging(serde_json::from_value(edge.into())?)?,
        }
        Ok(None)
    };
    run().map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_and_fixed_frames_keep_one_bar_with_the_right_controls() {
        for mac in [false, true] {
            for (label, scalable) in [
                ("main", true), ("online-kifu", true), ("yike-browser", true), ("commentary", true),
                ("hawkeye", true), ("hawkeye-sub", true), ("suggestions", true), ("suggestions-sub", true),
                ("gtp-console", true), ("control-panel", true), ("big-winrate", true),
                ("batch-table", false), ("portable-start", false),
            ] {
                let frame = policy(label, mac).unwrap();
                assert!(frame.product_bar, "{label}");
                assert_eq!(frame.overlay, mac, "{label}");
                assert_eq!(frame.scalable, scalable, "{label}");
                assert_eq!(frame.allows(&Action::Maximize), scalable, "{label}");
                assert_eq!(frame.allows(&Action::Resize("East".into())), scalable && !mac, "{label}");
                assert!(frame.allows(&Action::Close) && frame.allows(&Action::Drag));
            }
        }
    }

    #[test]
    fn exceptions_and_unclassified_windows_never_get_ordinary_controls() {
        for label in ["independent-main", "independent-sub", "readboard-float", "tsumego-capture-1-0"] {
            let frame = policy(label, true).unwrap();
            assert!(!frame.product_bar && !frame.overlay && !frame.allows(&Action::Close));
        }
        let panel = policy("tsumego-tool", true).unwrap();
        assert!(panel.product_bar && !panel.overlay && !panel.scalable);
        assert!(classified("unknown").is_err());
        assert!(classified("tsumego-capture-other").is_err());
        assert!(policy("yike-page", false).is_none());
    }

    #[test]
    fn classification_is_not_authorization() {
        assert!(authorized("gtp-console"));
        assert!(authorized("batch-table"));
        assert!(authorized("portable-start"));
        for label in ["suggestions", "suggestions-sub", "control-panel", "big-winrate"] {
            assert!(authorized(label), "{label}");
        }
        for label in ["main", "yike-page", "yike-bar", "online-kifu", "hawkeye", "unknown"] {
            assert!(!authorized(label), "{label}");
        }
    }
}
