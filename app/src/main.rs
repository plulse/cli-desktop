#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The windows, the tray icon and the way in from outside. What they show and do is in `state`.
#[cfg(target_os = "linux")]
mod layer;
mod settings;
mod state;
#[cfg(windows)]
mod update;

use serde::Serialize;
use state::{Reply, State, View};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;

const QUICK_WIDTH: f64 = 680.0;
/// Only Windows lets a program take a shortcut for itself. On Linux the desktop's own settings run "cli-desktop quick".
#[cfg(windows)]
const SHORTCUT: &str = "ctrl+alt+space";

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
async fn run(app: AppHandle, q: String) -> Reply {
    #[cfg(windows)]
    if matches!(cli_core::cmd::parse(&q), cli_core::cmd::Cmd::Update) {
        return update::install(&app).await;
    }
    let r = state(&app).run(&q);
    tell(&app);
    if r.quit {
        app.exit(0);
    }
    r
}

#[tauri::command]
async fn preview(q: String) -> Option<String> {
    cli_core::cmd::preview(&q)
}

/// The words to look for, or none if this is a command or a sum.
#[tauri::command]
async fn searched(q: String) -> Option<String> {
    match cli_core::cmd::parse(&q) {
        cli_core::cmd::Cmd::Find(s) if !s.is_empty() => Some(s),
        _ => None,
    }
}

/// Changes one note or task: tick, delete, edit, or clear for all that are ticked.
#[tauri::command]
async fn change(app: AppHandle, what: String, id: String, text: String) -> bool {
    let done = state(&app).edit_book(|b, now| match what.as_str() {
        "tick" => b.tick(&id, now),
        "delete" => b.delete(&id, now),
        "edit" => b.edit(&id, &text, now),
        "clear" => b.clear_ticked(now),
        _ => false,
    });
    tell(&app);
    done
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
async fn show_main(app: AppHandle, show: String) {
    open_main(&app);
    let _ = app.emit_to("main", "show", show);
}

#[tauri::command]
async fn hide_quick(app: AppHandle) {
    if let Some(w) = app.get_webview_window("quick") {
        let _ = w.hide();
    }
}

/// The quick prompt is as tall as what it shows.
#[tauri::command]
async fn fit_quick(app: AppHandle, height: f64) {
    let Some(w) = app.get_webview_window("quick") else { return };
    let size = LogicalSize::new(QUICK_WIDTH, height.clamp(40.0, 700.0));
    #[cfg(target_os = "linux")]
    {
        let v = w.clone();
        let _ = w.run_on_main_thread(move || {
            use gtk::prelude::{GtkWindowExt, WidgetExt};
            if let Ok(g) = v.gtk_window() {
                g.set_size_request(size.width as i32, size.height as i32);
                g.resize(size.width as i32, size.height as i32);
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = w.set_size(size);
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

/// What a second start does, since only one runs at a time: "cli-desktop quick", or just "cli-desktop".
fn asked(app: &AppHandle, args: &[String]) {
    if args.iter().any(|a| a == "quick") {
        toggle_quick(app);
    } else if !args.iter().any(|a| a == "--hidden") {
        open_main(app);
    }
}

#[cfg(windows)]
fn shortcut(app: &AppHandle) -> Option<&'static str> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    app.global_shortcut().is_registered(SHORTCUT).then_some(SHORTCUT)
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
                    .with_handler(|app, _, e| {
                        if e.state == ShortcutState::Pressed {
                            toggle_quick(app)
                        }
                    })
                    .build(),
            )
            .plugin(tauri_plugin_updater::Builder::new().build());
    }
    b = b.invoke_handler(tauri::generate_handler![
        view, run, preview, searched, change, info, autostart, notes_file, show_main, hide_quick, fit_quick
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
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                // Another program may have it. The options then say so.
                let _ = app.global_shortcut().register(SHORTCUT);
                tauri::async_runtime::spawn(update::watch(app.handle().clone()));
            }
            asked(app.handle(), &std::env::args().skip(1).collect::<Vec<_>>());
            let h = app.handle().clone();
            std::thread::spawn(move || loop {
                let changed = state(&h).tick();
                if changed {
                    tell(&h);
                }
                std::thread::sleep(Duration::from_secs(1));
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
