//! The height Wayland leaves the panel. GTK is told neither where a window is nor where bars and docks
//! are, but the compositor fits a popup into the room there is, and tells its size and how far it had to
//! move it from its parent's top.

use gtk::gdk::{AnchorHints, Gravity, Rectangle, WindowTypeHint};
use gtk::prelude::*;
use tauri::{AppHandle, Manager, WebviewWindow};

use super::{APPEARING, Host, LABEL, Rect, WorkArea, changed, physical};

/// The least height it is cut to (logical): the title bar and the engine's line (77), the bottom row
/// (44, or 80 where its buttons take two rows) and, with one row, a line of the page scrolling between
/// them. With less room below its top its end is out of sight.
const LEAST: i32 = 160;
/// No monitor leaves as little (logical): an answer of this height or less tells nothing.
const NO_ROOM: i32 = 300;

/// A monitor (GDK's logical pixels) and what it leaves a window.
#[derive(Clone, Copy)]
pub(super) struct Screen {
    geometry: Rectangle,
    scale: i32,
    height: i32,
    /// From the panel's top down, when last asked. The panel cannot be moved up from here.
    below: Option<i32>,
}

impl Screen {
    fn is(&self, geometry: Rectangle, scale: i32) -> bool { self.geometry == geometry && self.scale == scale }
}

/// The work area on Wayland: of the panel's monitor, or before it is shown of the main window's.
pub(super) fn area(app: &AppHandle, main: &WebviewWindow, window: &WebviewWindow) -> tauri::Result<Option<WorkArea>> {
    let shown = window.is_visible()?;
    let window = if shown { window } else { main }.gtk_window()?;
    let display = window.display();
    if display.type_().name() != "GdkWaylandDisplay" { return Ok(None); }
    let monitor = window.window().and_then(|window| display.monitor_at_window(&window));
    let known = app.state::<Host>().state.lock().unwrap().screen;
    let screen = match (known, monitor) {
        (Some(known), Some(monitor)) if known.is(monitor.geometry(), monitor.scale_factor()) => known,
        (_, Some(monitor)) => {
            // The whole monitor until the answer comes.
            let geometry = monitor.geometry();
            let screen = Screen { geometry, scale: monitor.scale_factor(), height: geometry.height(), below: None };
            app.state::<Host>().state.lock().unwrap().screen = Some(screen);
            ask(app, shown);
            screen
        }
        (Some(known), None) => known,
        (None, None) => return Ok(None),
    };
    let height = screen.below.filter(|_| shown).map_or(screen.height, |below| below.max(LEAST).min(screen.height));
    let scale = f64::from(screen.scale);
    let (w, h) = (physical(screen.geometry.width().into(), scale), physical(height.into(), scale));
    Ok(Some(WorkArea { bounds: Rect { x: 0, y: 0, w, h }, scale }))
}

/// Before the panel is shown, where nobody knows yet: bars and docks may have changed meanwhile.
pub(super) fn opening(app: &AppHandle) {
    if let Some(screen) = app.state::<Host>().state.lock().unwrap().screen.as_mut() { screen.below = None; }
    ask(app, false);
}

/// Its content has another height: how much of it fits where the panel is now?
pub(super) fn grown(app: &AppHandle) { ask(app, true); }

/// The pointer comes back to the panel after the user moved it, which sends nothing else.
pub(super) fn entered(app: &AppHandle, window: &gtk::ApplicationWindow) {
    let cut = app.state::<Host>().state.lock().unwrap().tool.as_ref()
        .is_some_and(|tool| tool.height.is_some_and(|height| height.ceil() as i32 > window.allocated_height()));
    if cut { ask(app, true); }
}

/// Asks for the height of the main window's monitor, or of the `panel`'s and from its top down. Nobody sees
/// the popup, and it takes neither the keyboard nor a press. One at a time, for GDK shows no second one
/// beside it: what is wanted meanwhile, the latest only, is asked once this one is gone.
fn ask(app: &AppHandle, panel: bool) {
    let host = app.state::<Host>();
    let screen = {
        let mut state = host.state.lock().unwrap();
        if let Some(next) = &mut state.asking { *next = Some(panel); return; }
        let Some(screen) = state.screen else { return; };
        screen
    };
    let Some(window) = app.get_webview_window(if panel { LABEL } else { "main" }) else { return; };
    let (Ok(true), Ok(parent)) = (window.is_visible(), window.gtk_window()) else { return; };
    let popup = gtk::Window::new(gtk::WindowType::Popup);
    popup.set_type_hint(WindowTypeHint::Tooltip);
    popup.set_transient_for(Some(&parent));
    popup.set_destroy_with_parent(true);
    popup.set_accept_focus(false);
    popup.set_opacity(0.0);
    popup.set_size_request(1, screen.geometry.height());
    popup.realize();
    let Some(surface) = popup.window() else { return; };
    surface.input_shape_combine_region(&gtk::cairo::Region::create(), 0, 0);
    host.state.lock().unwrap().asking = Some(None);
    let gone = app.clone();
    popup.connect_destroy(move |_| {
        let next = {
            let host = gone.state::<Host>();
            let mut state = host.state.lock().unwrap();
            state.asking.take().flatten().filter(|_| state.tool.is_some())
        };
        if let Some(panel) = next { ask(&gone, panel); }
    });
    let (app, asking, parent) = (app.clone(), popup.clone(), parent.window());
    surface.connect_local("moved-to-rect", false, move |values| {
        let (Ok(surface), Some(parent)) = (values[0].get::<gtk::gdk::Window>(), &parent) else { return None; };
        let height = surface.height();
        // Beside a parent only just shown, not yet given its place, there is no room at all.
        if height > NO_ROOM {
            let host = app.state::<Host>();
            let mut state = host.state.lock().unwrap();
            if let Some(asked) = state.screen.as_mut().filter(|asked| asked.is(screen.geometry, screen.scale)) {
                asked.height = height;
                if panel { asked.below = Some(height + surface.position().1 - parent.position().1); }
            }
        }
        let (app, asking) = (app.clone(), asking.clone());
        gtk::glib::idle_add_local_once(move || {
            // SAFETY: a toplevel of this function's own.
            unsafe { asking.destroy(); }
            changed(&app);
        });
        None
    });
    surface.move_to_rect(&Rectangle::new(0, 0, 1, 1), Gravity::NorthWest, Gravity::NorthWest, AnchorHints::SLIDE_Y | AnchorHints::RESIZE_Y, 0, 0);
    popup.show();
    gtk::glib::timeout_add_local_once(APPEARING, move || {
        // SAFETY: as above; without an answer it goes too, and destroying it twice does nothing.
        unsafe { popup.destroy(); }
    });
}
