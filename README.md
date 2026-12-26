# CLI Desktop

Notes and tasks for Linux and Windows, in a terminal style. It shares one notes file with [CLI Launcher](https://github.com/plulse/cli-launcher) on Android, through a folder that a sync app such as Filen keeps up to date.

**In progress.** There is nothing to install yet. The main window, quick prompt and shared notes file work; installers and updates come next.

- `core/`: notes, commands and the shared file, with no window. `notes.rs` joins copies, `sync.rs` reads and writes the file, `cmd.rs` reads what is typed, `calc.rs` and `units.rs` work out answers.
- `app/`: the windows, tray icon and settings. `state.rs` is what they show and do, `layer.rs` puts the quick prompt above everything on Wayland.
- `ui/`: the pages the windows show, in plain HTML, CSS and JavaScript.
- `notes-format/`: the file's rules and test cases, copied from the launcher.

Tests: `cargo test`, and `app/tests/windows.ps1` uses the real program on Windows. They use made-up files only. Set `CLI_DESKTOP_DIR` to try it without touching your own notes.

On Linux it needs `webkit2gtk-4.1` and `gtk-layer-shell` to build and run. Run `cli-desktop quick` for the quick prompt.

Notes stay on your computer and in the file you choose.
