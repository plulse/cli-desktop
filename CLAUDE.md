# CLI Desktop

Notes and tasks for Linux (Arch, KDE on Wayland) and Windows. README.md says how the code is laid out and how to test and publish.

## Rules

- **Never lose a note.** Save this computer's own copy first, and never change or delete a conflict copy. Test with made-up files only, never the user's.
- **Follow `notes-format/` exactly.** It belongs to plulse/cli-launcher: change it there first, copy it here, and name the commit in `SOURCE.md`. `packaging/format-check.sh` checks that. Don't change or release the launcher from here.
- **Commands** use the same words and answers as the launcher.
- **Privacy.** Notes go nowhere except the chosen file, and the internet is only for updates. This repository is public: never commit keys, notes or personal details.
- **The updater and pacman keys must stay the same**, or installed copies refuse updates.

## Versions and releases

- Add 0.1 for features and 0.0.1 for fixes. The version is in `app/Cargo.toml`, `Cargo.lock` and `packaging/arch/PKGBUILD`, with an entry at the top of `CHANGELOG.md`.
- Push finished, tested commits to `main` without asking. Release only when the user says so, such as "push 1.1.0". The release makes the `v` tag.
- Test each commit once. A release uses the checks that commit already passed on `main`, and only runs those that are missing.
- Push once per finished update, not after each step. To try something on Windows, use a separate branch.
- The Windows installer test is slow, so it runs before a release, or when the installer or updater changes. If another file starts to matter to them, add it in `installer.yml`. Nothing is tested when only `README.md`, `CLAUDE.md` or `CHANGELOG.md` changes.
- Never rewrite history or move a tag without asking.

## Before pushing

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. For a change to the windows, also look at it running. GitHub tests Linux, Arch and Windows, and takes pictures. Say plainly what was not tested.

## Things that were hard to find

- WebKitGTK 2.54 leaves parts of a see-through window out if `WEBKIT_DISABLE_DMABUF_RENDERER` is set. `main.rs` uses another setting.
- On Windows, showing a window through Tauri also gives it the keyboard. The panel is shown in another way.
- Another program can miss the first copy keys sent to it, so `selected.rs` tries again.
- Synthetic key presses don't reach GTK file dialogs on headless sway. Use Xvfb and xdotool for those.
