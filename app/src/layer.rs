//! Puts the quick prompt above every window, with the keyboard, and the panel at the edge of the screen, on Wayland desktops that allow it
//! (KDE, Sway and others, but not GNOME). An ordinary window there can't raise itself or take the keyboard.
use gtk::ffi::GtkWindow;
use gtk::glib::translate::ToGlibPtr;
use std::ffi::{c_char, c_int};

// From gtk-layer-shell.h, version 0.6 or later.
const BOTTOM: c_int = 1;
const TOP: c_int = 2;
const OVERLAY: c_int = 3;
const LEFT_EDGE: c_int = 0;
const RIGHT_EDGE: c_int = 1;
const TOP_EDGE: c_int = 2;
const KEYBOARD_NONE: c_int = 0;
const KEYBOARD_EXCLUSIVE: c_int = 1;

#[link(name = "gtk-layer-shell")]
extern "C" {
    fn gtk_layer_is_supported() -> c_int;
    fn gtk_layer_init_for_window(w: *mut GtkWindow);
    fn gtk_layer_set_namespace(w: *mut GtkWindow, name: *const c_char);
    fn gtk_layer_set_layer(w: *mut GtkWindow, layer: c_int);
    fn gtk_layer_set_anchor(w: *mut GtkWindow, edge: c_int, on: c_int);
    fn gtk_layer_set_margin(w: *mut GtkWindow, edge: c_int, size: c_int);
    fn gtk_layer_set_keyboard_mode(w: *mut GtkWindow, mode: c_int);
}

fn pointer(window: &gtk::ApplicationWindow) -> *mut GtkWindow {
    let app: *mut gtk::ffi::GtkApplicationWindow = window.to_glib_none().0;
    app.cast()
}

/// Must be called before the window is first shown. Gives back whether the desktop allows it.
pub fn float(window: &gtk::ApplicationWindow) -> bool {
    let w = pointer(window);
    // Safe: `w` is a live window for the whole of this call, which runs on GTK's own thread.
    unsafe {
        if gtk_layer_is_supported() == 0 {
            return false;
        }
        gtk_layer_init_for_window(w);
        gtk_layer_set_namespace(w, c"cli-desktop-quick".as_ptr());
        gtk_layer_set_layer(w, OVERLAY);
        gtk_layer_set_anchor(w, TOP_EDGE, 1);
        gtk_layer_set_margin(w, TOP_EDGE, 180);
        gtk_layer_set_keyboard_mode(w, KEYBOARD_EXCLUSIVE);
    }
    true
}

/// Must be called before the panel is first shown, and only if `float` could do its part.
pub fn init_panel(window: &gtk::ApplicationWindow) {
    let w = pointer(window);
    // Safe: as above.
    unsafe {
        gtk_layer_init_for_window(w);
        gtk_layer_set_namespace(w, c"cli-desktop-panel".as_ptr());
        gtk_layer_set_anchor(w, TOP_EDGE, 1);
        for e in [LEFT_EDGE, RIGHT_EDGE, TOP_EDGE] {
            gtk_layer_set_margin(w, e, 12);
        }
        gtk_layer_set_keyboard_mode(w, KEYBOARD_NONE);
    }
}

pub fn panel(window: &gtk::ApplicationWindow, left: bool, back: bool) {
    let w = pointer(window);
    // Safe: as above.
    unsafe {
        gtk_layer_set_layer(w, if back { BOTTOM } else { TOP });
        gtk_layer_set_anchor(w, LEFT_EDGE, left.into());
        gtk_layer_set_anchor(w, RIGHT_EDGE, (!left).into());
    }
}
