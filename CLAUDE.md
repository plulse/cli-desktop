# CLI Desktop

Notes and tasks for Linux (Arch, KDE on Wayland) and Windows. `README.md` says how the code is laid out and how to test and publish. CLI Launcher (`plulse/cli-launcher`), CLI Keyboard (`plulse/cli-keyboard`), CLI Dictionary (`plulse/cli-dictionary`), CLI GIFs (`plulse/cli-gifs`) and CLI Touch (`plulse/cli-touch`) are its siblings, each worked on in its own threads of the same project.

## The same in all six apps

CLI Launcher, CLI Desktop, CLI Keyboard, CLI Dictionary, CLI GIFs and CLI Touch carry this part word for word. Change it in `plulse/cli-launcher` first, then start a thread for each of the other five apps to copy it.

- **Pushing:** finished, tested commits go to `main` without asking. Push once per finished update, not after each step, and to one branch at a time, so that GitHub doesn't test the same code twice. Try things out on a separate branch. No pull requests unless asked, and never rewrite history or move a tag without asking.
- **Versions:** up 0.1 for features, 0.0.1 for fixes. Nothing else.
- **Testing:** GitHub tests every push that changes more than text. Each change is tested once: a release uses the pass that same code already has, on any branch, and only runs what is missing. Run the tests a change needs here before pushing, a new test alone before the rest, and look at pictures of any screen that changed. Slow tests that only matter to a release run before a release.
- **When a test fails on GitHub:** read the full log and any crash log before changing anything, and have the test print them if it doesn't. If the cause is still not clear, try several fixes at once on a separate branch, instead of one after another.
- **Virtual phone:** Android's emulator 37.3 crashes when an app is left, as Android saves a picture of it. It isn't the app's fault. So a phone test first makes a small helper app the phone's owner (`dpm set-device-owner`), which forbids those pictures with `setScreenCaptureDisabled`. `phone/pebble` and `install` in `phone/test.py` in `plulse/cli-launcher` show how. A phone test without that leaves the app last, after everything else is checked.
- **Releasing:** only when the owner says so, such as "release 1.15.0". Yes to a feature or a plan is not yes to a release. GitHub builds, signs, checks and publishes. Then download the published file, check its version, key and permissions, and only then say it can be installed.
- **After each release:** once it is checked, review it in the same reply: what was done, how it was done, how long each part took, what went wrong or was done twice, and what would make the next one quicker or better. Measure from the run times, commits and the thread's record, and say what is an estimate. Keep it to about a page, with at most three improvements, best first, and what each would save. Say so if there are none. Don't make them until the owner picks. If one would help the other apps, start a thread for each of them once it is picked.
- **Waiting:** wait to be told when a run is finished instead of checking again and again, because each check rereads the whole conversation. If nothing will tell you, set one check-in for just after the run should end. The usual times are under Building and testing, Tests or Releasing below.
- **Replies:** tag important claims 🟢 **[Certain]** with hard evidence, 🟡 **[Likely]** for a strong inference, 🔴 **[Guessing]** when filling a gap. Use APA references for outside sources. Point out better options. Any length is fine, but don't repeat things at the end. Say plainly what was not tested, and what the owner has to try.
- **Public repository:** never commit signing keys, real names, email addresses or real notes. Test data is made up.
- **Keys:** the signing key stays the same for good, or installed copies can't update.
- **Threads:** work happens in threads of the **CLI apps** project. Start a new thread for each app and batch of work, named after it, such as "Launcher 1.16: checklists on PC".
- **New app:** at the start, ask the owner for all of its setup in one list: the repository, the Claude app's access to it as a step of its own, the signing key as a secret, and any website the building needs. As soon as the repository exists, check that it can be pushed to, and say so straight away if it can't. Build what doesn't need them meanwhile.
- **Shared tables:** when numbers in `answers/` in `plulse/cli-launcher` are new or change, the owner checks them before the other apps start to copy them.
- **Shared notes file:** its rules are in `notes-format/` in `plulse/cli-launcher`. Change them there first.

## Only here

- **Never lose a note.** Save this computer's own copy first, and never change or delete a conflict copy.
- **`notes-format/` and `answers/` are copies.** Follow them exactly, and name the launcher commit they came from in their `SOURCE.md`. `packaging/format-check.sh` fails if they differ from that commit, and warns if the launcher has changed since. Don't change or release the launcher from here.
- **Commands** use the same words and answers as the launcher.
- **Internet** is only for updates. Notes go nowhere except the chosen file.
- **Two signing keys:** one for the Windows updater and one for pacman.
- **Libraries' notices:** after a change to `Cargo.lock`, run `packaging/notices.py` and commit `licences/libraries.txt`. The tests fail if it is out of date.
- **The version** is in `app/Cargo.toml`, `Cargo.lock` and `packaging/arch/PKGBUILD`, with an entry at the top of `CHANGELOG.md`. The release makes the `v` tag.

## Tests

- Before pushing: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. One test: `cargo test --workspace <part of its name>`. For a change to the windows, also look at it running. For a change to dates, run `tools/weekdays.sh` too: it runs the tests on each day of a week. GitHub runs it on every push.
- GitHub tests Linux, Arch and Windows, and takes pictures. That takes 4 to 5 minutes, so check in after 5. It keeps the built libraries between runs, and takes about 7 when it has to build them again: after Arch updates Rust or a window library, or on `main` after a week without a run. It skips a push that only changes `README.md`, `CLAUDE.md` or `CHANGELOG.md`.
- The Windows installer test is slow, up to 12 minutes, so check in after 13. It runs before a release, or when the installer or updater changes. If another file starts to matter to them, add it in `installer.yml`.
- In a test of the real program, wait for its window and not for a fixed time.
- When the look changes, send the owner a picture of it at the settings they use, before asking about a release.
- A release can be started while the checks are still running. It builds meanwhile, waits for them, and publishes only if they pass. That usually takes about 6 minutes with the installer test, or 4 to 5 if everything has passed already, so check in after 7, and once more 4 minutes later if it is still running. It keeps the built libraries between releases, and the Windows build takes 3 to 4 minutes longer when it has to build them again: after a week without a release, or when Rust or a library changes. `tools/tested.sh test` and `tools/tested.sh installer` say what the code here has passed.
- The installer test builds without full optimising, to save time. What is released is built in full.
- After a release, check the three pacman signatures against `packaging/cli-desktop.asc`, and the one in `latest.json` against the key in `app/tauri.conf.json`.

## Things that were hard to find

- WebKitGTK 2.54 leaves parts of a see-through window out if `WEBKIT_DISABLE_DMABUF_RENDERER` is set. `main.rs` uses another setting.
- On Windows, showing a window through Tauri also gives it the keyboard. The panel is shown in another way.
- Another program can miss the first copy keys sent to it, so `selected.rs` tries again.
- Synthetic key presses don't reach GTK file dialogs on headless sway. Use Xvfb and xdotool for those.
