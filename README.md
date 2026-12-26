# CLI Desktop

Notes and tasks for Linux and Windows, in a terminal style. It shares one notes file with [CLI Launcher](https://github.com/plulse/cli-launcher) on Android, through a folder that a sync app such as Filen keeps up to date.

**In progress.** There is nothing to install yet. The part that reads, joins and saves notes is done and tested; the window comes next.

- `core/`: notes, commands and the shared file, with no window. `notes.rs` joins copies, `sync.rs` reads and writes the file, `cmd.rs` reads what is typed, `calc.rs` and `units.rs` work out answers.
- `notes-format/`: the file's rules and test cases, copied from the launcher.

Tests: `cargo test`. They use made-up files only.

Notes stay on your computer and in the file you choose.
