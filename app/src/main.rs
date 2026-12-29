#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The windows, the tray icon and the way in from outside. What they show and do is in `state`.
#[cfg(target_os = "linux")]
mod layer;
mod notice;
mod open;
mod picture;
mod selected;
mod settings;
mod state;
#[cfg(windows)]
mod update;

use notice::{Kind, Notice};
use serde::Serialize;
use state::{Act, Pick, Reply, State, View};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;

const QUICK_WIDTH: f64 = 680.0;
const PANEL_WIDTH: f64 = 340.0;
#[cfg(not(target_os = "linux"))]
static PANEL_HEIGHT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(80);
/// Only Windows lets a program take a shortcut for itself. On Linux the desktop's own settings run "cli-desktop quick".
#[cfg(windows)]
const SHORTCUT: &str = "ctrl+alt+space";
#[cfg(windows)]
const SAVE: &str = "ctrl+alt+n";

/// The quick prompt holds the keyboard until it is closed, so losing it for a moment means nothing.
static LAYERED: AtomicBool = AtomicBool::new(false);

type Shared = Mutex<State>;

fn state(app: &AppHandle) -> MutexGuard<'_, State> {
    // The notes are whole even if something else went wrong while they were held.
    app.state::<Shared>().inner().lock().unwrap_or_else(|e| e.into_inner())
}

fn tell(app: &AppHandle) {
    let _ = app.emit("changed", ());
}

// Commands are async so that a slow disk never freezes the windows.

#[tauri::command]
async fn view(app: AppHandle) -> View {
    state(&app).view()
}

#[tauri::command]
async fn run(app: AppHandle, window: tauri::WebviewWindow, q: String) -> Reply {
    #[cfg(windows)]
    if matches!(cli_core::cmd::parse(&q), cli_core::cmd::Cmd::Update) {
        return update::install(&app).await;
    }
    let r = execute(&app, &q);
    // It makes way for some things, and then the answer has to come another way.
    if window.label() == "quick" && !r.done && r.show.is_none() && !window.is_visible().unwrap_or(true) {
        said(&app, &r.text);
    }
    r
}

fn said(app: &AppHandle, text: &str) {
    if text.is_empty() {
        return;
    }
    let (title, body) = text.split_once('\n').unwrap_or((text, ""));
    let n = Notice {
        title: title.into(),
        body: body.into(),
        kind: Kind::Said,
    };
    notify(app, n);
}

/// Runs a command and whatever it asks of the windows. Choosing a file waits for the user, so never call this from
/// the thread that draws.
fn execute(app: &AppHandle, q: &str) -> Reply {
    let mut r = state(app).run(q);
    for a in std::mem::take(&mut r.acts) {
        // It is over every window and has the keyboard, so nobody could choose a file or select text under it.
        if let (Act::Picture(_) | Act::Export(_) | Act::Save, Some(w)) = (&a, app.get_webview_window("quick")) {
            let _ = w.hide();
        }
        match act(app, a) {
            Ok(None) => {}
            Ok(Some(n)) => {
                if !r.text.is_empty() {
                    r.text.push('\n');
                }
                r.text.push_str(&n.text);
                r.warn |= n.warn;
                r.done |= n.done;
            }
            Err(e) => {
                r.warn = true;
                r.text = e;
            }
        }
    }
    tell(app);
    if r.quit {
        app.exit(0);
    }
    r
}

fn act(app: &AppHandle, a: Act) -> Result<Option<Reply>, String> {
    let say = |text: String| Ok(Some(Reply { text, ..Default::default() }));
    match a {
        Act::Open(t) => open::open(&t).map_err(|e| format!("{} could not be opened: {e}", t.words())).map(|()| None),
        Act::Calendar(s) => {
            let p = state(app).dir().join("event.ics");
            std::fs::write(&p, s).map_err(|e| e.to_string())?;
            open::open(&open::Target::Path(p.clone()))
                .map_err(|e| format!("No calendar program opened it: {e}. The event is in {}", p.display()))
                .map(|()| None)
        }
        Act::Picture(kind) => {
            let d = app
                .dialog()
                .file()
                .set_title("Choose a picture")
                .add_filter("pictures", &["jpg", "jpeg", "png", "webp", "bmp", "gif"]);
            let Some(f) = d.blocking_pick_file() else {
                return say("Nothing was changed.".into());
            };
            let dir = state(app).dir().to_path_buf();
            f.into_path()
                .map_err(|e| e.to_string())
                .and_then(|f| picture::copy(&f, &dir))
                .map_err(|e| format!("That picture could not be read: {e}"))?;
            Ok(Some(state(app).picture(&kind)))
        }
        Act::Export(kind) => {
            let (name, what) = match kind.as_str() {
                "word" => ("docx", "Word document"),
                "csv" => ("csv", "table"),
                _ => ("txt", "text"),
            };
            let d = app.dialog().file().set_title("Export notes and tasks").add_filter(what, &[name]);
            let Some(f) = d.set_file_name(format!("notes.{name}")).blocking_save_file() else {
                return say("Nothing was exported.".into());
            };
            let mut f = f.into_path().map_err(|e| e.to_string())?;
            if f.extension().is_none() {
                f.set_extension(name);
            }
            // Its own file is not for this.
            if state(app).sync.file() == Some(f.as_path()) {
                return Err("That is the notes file. Pick another name.".into());
            }
            let b = {
                let s = state(app);
                match kind.as_str() {
                    "word" => cli_core::export::word(&s.book.items),
                    "csv" => cli_core::export::csv(&s.book.items).into_bytes(),
                    _ => cli_core::export::text(&s.book.items).into_bytes(),
                }
            };
            std::fs::write(&f, b).map_err(|e| format!("It could not be saved there: {e}"))?;
            say(format!("exported to {}", f.display()))
        }
        Act::Panel => {
            let h = app.clone();
            app.run_on_main_thread(move || place_panel(&h)).map_err(|e| e.to_string())?;
            Ok(None)
        }
        Act::Shortcuts => {
            #[cfg(windows)]
            listen_for_shortcuts(app);
            Ok(None)
        }
        Act::Save => {
            let s = selected::text().map_err(|e| format!("The selected text could not be read: {e}"))?;
            let s = s.trim();
            if s.is_empty() {
                return Err("Nothing is selected.".into());
            }
            if s.len() > 20_000 {
                return Err("That is too long for a note.".into());
            }
            state(app).edit_book(|b, now| b.add(true, s, now));
            let first: String = s.lines().next().unwrap_or("").chars().take(80).collect();
            Ok(Some(Reply {
                text: format!("saved: {first}"),
                done: true,
                ..Default::default()
            }))
        }
    }
}

/// Runs a command that came from outside the windows, and answers with a notification, or in the main window
/// if there is something to see there.
fn from_outside(app: &AppHandle, q: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        let r = execute(&app, &q);
        if let Some(what) = r.show {
            let what = if what == "find" { q } else { what.into() };
            open_main(&app);
            let _ = match r.pick {
                Some(p) => app.emit_to("main", "pick", p),
                None => app.emit_to("main", "show", what),
            };
        } else {
            said(&app, &r.text);
        }
    });
}

fn notify(app: &AppHandle, n: Notice) {
    let (h, kind) = (app.clone(), n.kind.clone());
    notice::show(n, move |button| match (kind, button) {
        (_, "default") => {
            let g = h.clone();
            let _ = h.run_on_main_thread(move || open_main(&g));
        }
        (Kind::Due(id, due), b) => {
            state(&h).pressed(&id, &due, b);
            tell(&h);
        }
        _ => {}
    });
}

#[tauri::command]
async fn preview(app: AppHandle, q: String) -> Option<(String, bool)> {
    state(&app).preview(&q)
}

/// The words to look for, or none if this is a command or a sum.
#[tauri::command]
async fn searched(app: AppHandle, q: String) -> Option<String> {
    state(&app).searched(&q)
}

/// The programs that match some words, best first.
#[tauri::command]
async fn programs(app: AppHandle, q: String) -> Vec<String> {
    let s = state(&app);
    open::matching(&s.programs, &q).into_iter().take(3).map(|p| p.name.clone()).collect()
}

/// The background picture.
#[tauri::command]
async fn background(app: AppHandle) -> Option<String> {
    let dir = state(&app).dir().to_path_buf();
    picture::link(&dir)
}

#[tauri::command]
async fn alerts(app: AppHandle, on: bool) {
    state(&app).alerts(on);
}

#[derive(Serialize)]
struct Changed {
    done: bool,
    text: String,
}

/// Changes one note or task: tick, delete, edit, due, did, pin, up, down, or clear for all that are ticked.
#[tauri::command]
async fn change(app: AppHandle, what: String, id: String, text: String) -> Changed {
    let (done, text) = state(&app).change(&what, &id, &text);
    tell(&app);
    Changed { done, text }
}

#[derive(Serialize)]
struct Info {
    /// The shortcut for the quick prompt, or none if the desktop has to be told.
    shortcut: Option<&'static str>,
    autostart: bool,
}

#[tauri::command]
async fn info(app: AppHandle) -> Info {
    Info {
        shortcut: shortcut(&app),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
    }
}

#[tauri::command]
async fn autostart(app: AppHandle, on: bool) -> Result<(), String> {
    let a = app.autolaunch();
    if on { a.enable() } else { a.disable() }.map_err(|e| e.to_string())
}

#[tauri::command]
async fn notes_file(app: AppHandle, what: String) -> Option<Reply> {
    let pick = app.dialog().file().add_filter("notes file", &["json"]);
    let r = match what.as_str() {
        "open" => state_file(&app, pick.set_title("Choose the notes file").blocking_pick_file()?, false),
        "new" => state_file(
            &app,
            pick.set_title("Make a new notes file").set_file_name("cli-notes.json").blocking_save_file()?,
            true,
        ),
        _ => state(&app).forget_file(),
    };
    tell(&app);
    Some(r)
}

fn state_file(app: &AppHandle, f: tauri_plugin_dialog::FilePath, new: bool) -> Reply {
    match f.into_path() {
        Ok(p) => state(app).use_file(&p, new),
        Err(e) => Reply {
            text: e.to_string(),
            warn: true,
            ..Default::default()
        },
    }
}

#[tauri::command]
async fn show_main(app: AppHandle, show: String, pick: Option<Pick>) {
    open_main(&app);
    let _ = match pick {
        Some(p) => app.emit_to("main", "pick", p),
        None => app.emit_to("main", "show", show),
    };
}

#[tauri::command]
async fn hide_quick(app: AppHandle) {
    if let Some(w) = app.get_webview_window("quick") {
        let _ = w.hide();
    }
}

/// The quick prompt and the panel are as tall as what they show.
#[tauri::command]
async fn fit(app: AppHandle, window: tauri::WebviewWindow, height: f64) {
    let (wide, most) = if window.label() == "panel" {
        (PANEL_WIDTH, 2000.0)
    } else {
        (QUICK_WIDTH, 700.0)
    };
    let size = LogicalSize::new(wide, height.clamp(40.0, most));
    #[cfg(target_os = "linux")]
    {
        let w = window.clone();
        let _ = app.run_on_main_thread(move || {
            use gtk::prelude::{GtkWindowExt, WidgetExt};
            if let Ok(g) = w.gtk_window() {
                g.set_size_request(size.width as i32, size.height as i32);
                g.resize(size.width as i32, size.height as i32);
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    if window.label() == "panel" {
        PANEL_HEIGHT.store(size.height as u32, Relaxed);
        let h = app.clone();
        let _ = app.run_on_main_thread(move || place_panel(&h));
    } else {
        let _ = window.set_size(size);
    }
}

/// Shows or hides the panel, at its side of the screen, over or under other windows.
fn place_panel(app: &AppHandle) {
    let Some(w) = app.get_webview_window("panel") else { return };
    let p = state(app).settings.panel.clone();
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let (Ok(h), Ok(Some(m))) = (w.hwnd(), w.primary_monitor()) else { return };
        let (area, scale) = (m.work_area(), m.scale_factor());
        let px = |n: f64| (n * scale).round() as i32;
        let (wide, high) = (px(PANEL_WIDTH), px(PANEL_HEIGHT.load(Relaxed).into()));
        let x = if p.left { px(12.0) } else { area.size.width as i32 - wide - px(12.0) };
        let (x, y) = (area.position.x + x, area.position.y + px(12.0));
        let level = if p.back { HWND_BOTTOM } else { HWND_TOPMOST };
        // Tauri's own way of showing a window also gives it the keyboard, which belongs to whatever is being used.
        // Safe: the window lives as long as the program.
        unsafe {
            if p.on {
                SetWindowPos(h.0, level, x, y, wide, high, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            } else {
                ShowWindow(h.0, SW_HIDE);
            }
        }
    }
    #[cfg(not(windows))]
    {
        if !p.on {
            let _ = w.hide();
            return;
        }
        // Only for desktops that can't do it the other way.
        let _ = w.set_always_on_top(!p.back);
        #[cfg(target_os = "linux")]
        if LAYERED.load(Relaxed) {
            if let Ok(g) = w.gtk_window() {
                layer::panel(&g, p.left, p.back);
            }
        }
        let _ = w.show();
    }
}

fn open_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn toggle_quick(app: &AppHandle) {
    let Some(w) = app.get_webview_window("quick") else { return };
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
    } else {
        let _ = app.emit_to("quick", "opened", ());
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// What a second start does, since only one runs at a time: "cli-desktop quick", "cli-desktop run <command>",
/// or just "cli-desktop".
fn asked(app: &AppHandle, args: &[String]) {
    let first = args.first().map(String::as_str);
    if first == Some("quick") {
        toggle_quick(app);
    } else if first == Some("run") && args.len() > 1 {
        from_outside(app, args[1..].join(" "));
    } else if first == Some("save") {
        from_outside(app, "save".into());
    } else if !args.iter().any(|a| a == "--hidden") {
        open_main(app);
    }
}

#[cfg(windows)]
fn shortcut(app: &AppHandle) -> Option<&'static str> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    app.global_shortcut().is_registered(SHORTCUT).then_some(SHORTCUT)
}
/// The user's own shortcuts work over any program if they hold two keys or more, such as ctrl+alt+t.
/// Others would take keys that programs use, so they only work in this one's windows.
#[cfg(windows)]
fn listen_for_shortcuts(app: &AppHandle) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let g = app.global_shortcut();
    let _ = g.unregister_all();
    // Another program may have one of them. The options then say so.
    let _ = g.register(SHORTCUT);
    let _ = g.register(SAVE);
    for k in state(app).settings.shortcuts.keys().filter(|k| k.matches('+').count() > 1) {
        let _ = g.register(k.as_str());
    }
}

/// The command for a shortcut that was pressed.
#[cfg(windows)]
fn command_for(app: &AppHandle, pressed: &tauri_plugin_global_shortcut::Shortcut) -> Option<String> {
    let is = |k: &str| k.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|s| s.id() == pressed.id());
    let own = state(app).settings.shortcuts.iter().find(|(k, _)| is(k)).map(|(_, c)| c.clone());
    own.or_else(|| is(SAVE).then(|| "save".into()))
}

#[cfg(not(windows))]
fn shortcut(_: &AppHandle) -> Option<&'static str> {
    None
}

fn windows(app: &tauri::App) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("CLI Desktop")
        .inner_size(1100.0, 720.0)
        .min_inner_size(480.0, 360.0)
        .center()
        .theme(Some(tauri::Theme::Dark))
        .transparent(true)
        .visible(false)
        .build()?;
    let _quick = WebviewWindowBuilder::new(app, "quick", WebviewUrl::App("quick.html".into()))
        .title("CLI Desktop quick prompt")
        .inner_size(QUICK_WIDTH, 80.0)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(cfg!(target_os = "linux"))
        .always_on_top(true)
        .skip_taskbar(true)
        .center()
        .visible(false)
        .build()?;
    #[cfg(target_os = "linux")]
    if let Ok(g) = _quick.gtk_window() {
        LAYERED.store(layer::float(&g), Relaxed);
    }
    let _panel = WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("panel.html".into()))
        .title("CLI Desktop tasks")
        .inner_size(PANEL_WIDTH, 80.0)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(cfg!(target_os = "linux"))
        .skip_taskbar(true)
        .focused(false)
        // It must not take the keyboard from whatever is being used.
        .focusable(cfg!(target_os = "linux"))
        .visible(false)
        .build()?;
    #[cfg(target_os = "linux")]
    if LAYERED.load(Relaxed) {
        if let Ok(g) = _panel.gtk_window() {
            layer::init_panel(&g);
        }
    }
    place_panel(app.handle());
    Ok(())
}

fn tray(app: &tauri::App) -> tauri::Result<()> {
    let item = |id, text| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::with_items(app, &[&item("open", "open")?, &item("quick", "quick prompt")?, &item("quit", "quit")?])?;
    let mut t = TrayIconBuilder::with_id("tray")
        .tooltip("CLI Desktop")
        .menu(&menu)
        .show_menu_on_left_click(false);
    if let Some(i) = app.default_window_icon() {
        t = t.icon(i.clone());
    }
    t.on_menu_event(|app, e| match e.id.as_ref() {
        "open" => open_main(app),
        "quick" => toggle_quick(app),
        _ => app.exit(0),
    })
    .on_tray_icon_event(|t, e| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = e
        {
            open_main(t.app_handle());
        }
    })
    .build(app)?;
    Ok(())
}

fn main() {
    // Some Nvidia drivers show a blank window when WebKit shares pictures through the graphics card, so it uses
    // ordinary memory. Turning its newer way of drawing off altogether is no use: WebKit 2.54 then leaves out every
    // part of a see-through window but the last to change.
    #[cfg(target_os = "linux")]
    {
        std::env::remove_var("WEBKIT_DISABLE_DMABUF_RENDERER");
        std::env::set_var("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1");
    }

    let mut b = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| asked(app, &args[1.min(args.len())..])))
        .plugin(tauri_plugin_autostart::Builder::new().arg("--hidden").build())
        .plugin(tauri_plugin_dialog::init());
    #[cfg(windows)]
    {
        use tauri_plugin_global_shortcut::{Builder, ShortcutState};
        b = b
            .plugin(
                Builder::new()
                    .with_handler(|app, k, e| {
                        if e.state == ShortcutState::Pressed {
                            match command_for(app, k) {
                                Some(q) => from_outside(app, q),
                                None => toggle_quick(app),
                            }
                        }
                    })
                    .build(),
            )
            .plugin(tauri_plugin_updater::Builder::new().build());
    }
    b = b.invoke_handler(tauri::generate_handler![
        view, run, preview, searched, programs, background, change, alerts, info, autostart, notes_file, show_main, hide_quick, fit
    ]);
    let app = b
        .setup(|app| {
            // Tests use a folder of their own, so they never touch real notes.
            let dir = match std::env::var_os("CLI_DESKTOP_DIR") {
                Some(d) => d.into(),
                None => app.path().app_data_dir()?,
            };
            app.manage::<Shared>(Mutex::new(State::open(&dir)?));
            windows(app)?;
            if let Err(e) = tray(app) {
                eprintln!("no tray icon: {e}");
            }
            #[cfg(windows)]
            {
                listen_for_shortcuts(app.handle());
                tauri::async_runtime::spawn(update::watch(app.handle().clone()));
            }
            asked(app.handle(), &std::env::args().skip(1).collect::<Vec<_>>());
            let h = app.handle().clone();
            std::thread::spawn(move || {
                let mut minute = 0;
                loop {
                    let (changed, notices) = {
                        let mut s = state(&h);
                        (s.tick(), s.ring())
                    };
                    // What is due today is overdue tomorrow, without anything else changing.
                    let m = state::now() / 60_000;
                    if changed || !notices.is_empty() || m != minute {
                        minute = m;
                        tell(&h);
                    }
                    for n in notices {
                        notify(&h, n);
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            });
            // Programs come and go, but not often, and looking takes a while on Windows.
            let h = app.handle().clone();
            std::thread::spawn(move || loop {
                let l = open::programs();
                state(&h).programs = l;
                std::thread::sleep(Duration::from_secs(600));
            });
            Ok(())
        })
        .on_window_event(|w, e| match e {
            // Closing leaves it in the tray, where the quick prompt still works.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = w.hide();
            }
            WindowEvent::Focused(false) if w.label() == "quick" && !LAYERED.load(Relaxed) => {
                let _ = w.hide();
            }
            _ => {}
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|app, e| {
            if let RunEvent::Exit = e {
                state(app).finish();
            }
        }),
        Err(e) => {
            eprintln!("CLI Desktop could not start: {e}");
            std::process::exit(1);
        }
    }
}
