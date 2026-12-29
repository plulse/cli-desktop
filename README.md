# CLI Desktop

Notes and tasks for Linux and Windows, in a terminal style. It shares one notes file with [CLI Launcher](https://github.com/plulse/cli-launcher) on Android, through a folder that a sync app such as Filen keeps up to date.

## Install

**Arch, CachyOS and similar.** Trust this project's key, then add its package source. After that, `sudo pacman -Syu` keeps it up to date.

```
curl -LO https://github.com/plulse/cli-desktop/releases/latest/download/cli-desktop.asc
sudo pacman-key --add cli-desktop.asc
sudo pacman-key --lsign-key 5A6A35AC6EDDB690E4132C1AB3812F9E99FBE31A
printf '\n[cli-desktop]\nSigLevel = Required\nServer = https://github.com/plulse/cli-desktop/releases/latest/download\n' | sudo tee -a /etc/pacman.conf
sudo pacman -Syu cli-desktop
```

On KDE, open it over any program with a shortcut of your own: System Settings > Keyboard > Shortcuts > Add New > Command, then `cli-desktop quick`. In the same place, `cli-desktop save` saves the text you have selected as a note, and `cli-desktop run <command>` runs any command. GNOME on Wayland shows the quick prompt and the panel as ordinary windows, and doesn't share selected text.

**Windows.** Get `cli-desktop-<version>-setup.exe` from [the newest release](https://github.com/plulse/cli-desktop/releases/latest). It needs no administrator rights. Windows warns that the publisher is unknown, because the installer has no paid certificate: choose More info, then Run anyway. Ctrl+Alt+Space opens the quick prompt, and Ctrl+Alt+N saves the selected text as a note. Type `update` to get a new version.

## Use it

Type `help` for every command. A task can be due or repeat: `task order plate fri 2pm`, `task bins out every mon 7am`, `task gym every mon wed fri`. With a target, such as `task gym, 5 times a week` or `twice a month`, it can be ticked on any days and shows how far you are: `3/5 this week`. A tag such as `#work` anywhere in the text groups notes and tasks. On a picked row: space ticks, `d` sets when it is due, `e` edits, `p` pins, ctrl+up and ctrl+down move it, and delete removes it. While editing, shift+enter starts a new line. ctrl+z undoes the last change.

`remind 3pm <what>` adds a task with a time, so the phone gets it too. `did gym yesterday` ticks a task for a day you forgot, also `did gym fri` or `did gym 3 days ago`. `did gym` asks which day, and `did` or `did fri` lists the tasks to tick for that day. On a picked row, `y` shows the last seven days. `done week` lists what you ticked, `week` is a weekly review, and `streak gym` shows how many times in a row you did a repeating task, or how many weeks in a row it reached its target.

`310ub40.4 6m x4` or `100x50x3 rhs 6m` gives the weight of steel, `tap m12` the tapping drill, and `bolt m12` the spanner and clearance hole. Both know UNC and UNF: `tap 1/2 unc`.

Notifications for tasks and the timer need the program to be running, so turn on "start with the computer" in the options (ctrl+,).

**Privacy.** Notes stay on your computer and in the file you choose. The only use of the internet is on Windows: once a day it asks GitHub whether there is a newer version.

## Work on it

- `core/`: notes, commands and the shared file, with no window. `notes.rs` joins copies, `sync.rs` reads and writes the file, `cmd.rs` reads what is typed, `calc.rs`, `units.rs` and `steel.rs` work out answers, `past.rs` reads the day in `did gym yesterday`, and `streak.rs` has streaks and the weekly review.
- `app/`: the windows, tray icon and settings. `state.rs` is what they show and do, `open.rs` finds and opens programs, `notice.rs` shows notifications, `selected.rs` reads the text selected in another program, `layer.rs` puts the quick prompt above everything on Wayland.
- `ui/`: the pages the windows show, in plain HTML, CSS and JavaScript.
- `notes-format/`: the file's rules and test cases, copied from the launcher.
- `answers/`: what all three apps must answer for sums, units, steel and bolts, and where the numbers come from, copied from the launcher too.

Tests: `cargo test`, and `app/tests/windows.ps1` uses the real program on Windows, `app/tests/install.ps1` installs, updates and removes it, and `packaging/arch-check.sh` installs the Arch package. They use made-up files only. Set `CLI_DESKTOP_DIR` to try it without touching your own notes.

On Linux it needs `webkit2gtk-4.1` and `gtk-layer-shell` to build and run. Run `cli-desktop quick` for the quick prompt.

To publish: set the version in `app/Cargo.toml`, add it to the top of `CHANGELOG.md`, push `main`, then in GitHub open Actions > Release > Run workflow. It needs the `SIGNING_KEY` secret, which is `tar cz updater.key pacman.key | base64 -w0`. Keep a copy of it safe: installed copies refuse updates signed with another key.

## Licence

The code is under the [MIT licence](LICENSE). Other people's parts keep their own: the Hack font (`licences/Hack.md`) and the libraries built into the program (`licences/libraries.txt`). All of it is installed with the program: in `/usr/share/licenses/cli-desktop` on Arch, and in the `licences` folder beside the program on Windows. After `Cargo.lock` changes, `packaging/notices.py` writes the list again.
