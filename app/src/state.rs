//! Everything the windows show, and what each command does. No windows in here.
use crate::settings::Settings;
use cli_core::cmd::{self, Cmd};
use cli_core::notes::{self, Book};
use cli_core::sync::{State as Saved, Store, Sync};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HELP: &str = "\
task <text>, tasks
note <text>, notes, note del 1
<words>              look for them
undo                 the last change
2400/3               work out a sum
25.4mm in            convert units
weight 2400x1200x6   plate, in mm
box clock off        on, off, left, right, up, down
size 120             text size
transparency 20      see the desktop behind
sync                 check the notes file now
update               get the newest version
options, version, quit";

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub struct State {
    dir: PathBuf,
    pub book: Book,
    store: Store,
    pub sync: Sync,
    pub settings: Settings,
    answers: Vec<(String, String)>,
    problem: Option<String>,
    /// The file as it was when last looked at, to notice when a sync app changes it.
    seen: Option<(SystemTime, u64)>,
    looked: i64,
    /// What to say about a newer version, if there is one.
    pub update: Option<String>,
}

#[derive(Serialize)]
pub struct Row {
    id: String,
    text: String,
    done: bool,
}

#[derive(Serialize)]
pub struct View {
    tasks: Vec<Row>,
    notes: Vec<Row>,
    answers: Vec<(String, String)>,
    undo: Option<String>,
    status: String,
    /// When the file was last seen to hold everything.
    saved: Option<i64>,
    warn: bool,
    settings: Settings,
    file: Option<String>,
    update: Option<String>,
    version: &'static str,
}

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    pub warn: bool,
    /// What the main window should show: tasks, notes, options, help, or find.
    pub show: Option<&'static str>,
    /// Notes or tasks were changed, so the quick prompt has done its job.
    pub done: bool,
    pub quit: bool,
}

fn say(text: impl Into<String>) -> Reply {
    Reply {
        text: text.into(),
        ..Default::default()
    }
}
fn warn(text: impl Into<String>) -> Reply {
    Reply {
        text: text.into(),
        warn: true,
        ..Default::default()
    }
}
fn show(what: &'static str) -> Reply {
    Reply {
        show: Some(what),
        ..Default::default()
    }
}

impl State {
    pub fn open(dir: &Path) -> std::io::Result<Self> {
        let (store, items) = Store::open(&dir.join("notes"))?;
        let settings = Settings::load(&dir.join("settings.json"));
        let sync = Sync::new(settings.file.clone());
        Ok(State {
            dir: dir.into(),
            book: Book::new(items),
            store,
            sync,
            settings,
            answers: vec![],
            problem: None,
            seen: None,
            looked: 0,
            update: None,
        })
    }

    pub fn view(&self) -> View {
        let rows = |note| {
            notes::live(&self.book.items, note)
                .into_iter()
                .map(|i| Row {
                    id: i.id.clone(),
                    text: i.text.clone(),
                    done: i.done,
                })
                .collect::<Vec<_>>()
        };
        let mut tasks = rows(false);
        tasks.sort_by_key(|t| t.done);
        let state = self.sync.state();
        View {
            tasks,
            notes: rows(true),
            answers: self.answers.clone(),
            undo: self.book.can_undo().map(Into::into),
            status: self.problem.clone().unwrap_or_else(|| self.sync.words()),
            saved: match state {
                Saved::Saved(t) if self.problem.is_none() => Some(t),
                _ => None,
            },
            warn: self.problem.is_some() || matches!(state, Saved::Failed(..)),
            settings: self.settings.clone(),
            file: self.settings.file.as_ref().map(|p| p.display().to_string()),
            update: self.update.clone(),
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    /// Runs what was typed.
    pub fn run(&mut self, q: &str) -> Reply {
        let done = |text: String| Reply {
            text,
            done: true,
            ..Default::default()
        };
        match cmd::parse(q) {
            Cmd::Help => Reply {
                text: HELP.into(),
                show: Some("help"),
                ..Default::default()
            },
            Cmd::Notes => show("notes"),
            Cmd::Tasks => show("tasks"),
            Cmd::Options => show("options"),
            Cmd::Version => say(format!("CLI Desktop {}", env!("CARGO_PKG_VERSION"))),
            Cmd::Undo => match self.undo() {
                Some((what, true)) => done(format!("undone: {what}")),
                Some((what, false)) => warn(format!("{what}: another device has changed that since, so it was left as it is")),
                None => warn("There is nothing to undo."),
            },
            Cmd::Sync if self.sync.file().is_none() => warn("No notes file is chosen. Type options."),
            Cmd::Sync => {
                self.check();
                say(self.sync.words())
            }
            // Windows never gets here: see `update` in main.
            Cmd::Update => say("Updates come with the rest of the computer's: sudo pacman -Syu"),
            Cmd::Quit => Reply {
                quit: true,
                ..Default::default()
            },
            Cmd::Note(t) => {
                self.edit_book(|b, now| b.add(true, &t, now));
                done(format!("saved: {t}"))
            }
            Cmd::Task(t) => {
                self.edit_book(|b, now| b.add(false, &t, now));
                done(format!("task added: {t}"))
            }
            Cmd::NoteDelete(n) => {
                let found = n
                    .checked_sub(1)
                    .and_then(|n| notes::live(&self.book.items, true).get(n).map(|i| (i.id.clone(), i.text.clone())));
                match found {
                    Some((id, text)) => {
                        self.edit_book(|b, now| b.delete(&id, now));
                        done(format!("deleted: {text}"))
                    }
                    None => warn(format!("There is no note {n}.")),
                }
            }
            Cmd::Transparency(n) => {
                self.settings.transparency = n;
                self.save_settings(format!("{n}% see-through"))
            }
            Cmd::Size(n) => {
                self.settings.size = n;
                self.save_settings(format!("text size {n}%"))
            }
            Cmd::Box { name, what } => {
                let s = self.settings.arrange(&name, &what);
                self.save_settings(s)
            }
            Cmd::Say(a) => self.answer(q, a),
            Cmd::Sum(Some(a)) => self.answer(q, format!("= {a}")),
            Cmd::Sum(None) => warn("That sum is not complete."),
            Cmd::Usage(s) => warn(format!("Use: {s}")),
            Cmd::PhoneOnly(w) => warn(format!("{w} only works on the phone.")),
            Cmd::Later(w) => warn(format!("{w} is not in this version yet.")),
            Cmd::Find(s) if s.is_empty() => Reply::default(),
            Cmd::Find(_) => show("find"),
        }
    }

    fn answer(&mut self, q: &str, a: String) -> Reply {
        let new = (q.trim().to_string(), a.clone());
        self.answers.retain(|x| *x != new);
        self.answers.insert(0, new);
        self.answers.truncate(20);
        say(a)
    }

    /// Changes notes or tasks, and saves this computer's own copy at once.
    pub fn edit_book(&mut self, f: impl FnOnce(&mut Book, i64) -> bool) -> bool {
        let t = now();
        let changed = f(&mut self.book, t);
        if changed {
            self.save_book(t);
        }
        changed
    }

    pub fn undo(&mut self) -> Option<(String, bool)> {
        let t = now();
        let r = self.book.undo(t);
        if r.is_some() {
            self.save_book(t);
        }
        r
    }

    fn save_book(&mut self, t: i64) {
        self.problem = self
            .store
            .save(&self.book.items, t)
            .err()
            .map(|e| format!("this computer could not save the last change: {e}"));
        self.sync.changed(t);
    }

    fn save_settings(&mut self, text: String) -> Reply {
        match self.settings.save(&self.dir.join("settings.json")) {
            Ok(()) => say(text),
            Err(e) => warn(format!("{text}, but it could not be remembered: {e}")),
        }
    }

    pub fn check(&mut self) -> bool {
        self.looked = now();
        let changed = self.sync.check(&mut self.book, &self.store, self.looked);
        self.seen = self.stamp();
        changed
    }

    fn stamp(&self) -> Option<(SystemTime, u64)> {
        let m = std::fs::metadata(self.sync.file()?).ok()?;
        Some((m.modified().ok()?, m.len()))
    }

    /// Once a second. Looks at the file when something is due, when it has changed, and once a minute.
    pub fn tick(&mut self) -> bool {
        if self.sync.file().is_none() {
            return false;
        }
        let t = now();
        // A clock that was put back must not stop the checks.
        if !self.sync.due(t) && self.stamp() == self.seen && (0..60_000).contains(&(t - self.looked)) {
            return false;
        }
        let before = self.sync.words();
        self.check() || before != self.sync.words() || matches!(self.sync.state(), Saved::Saved(_))
    }

    /// Before closing: one last save if something is waiting.
    pub fn finish(&mut self) {
        if matches!(self.sync.state(), Saved::Saving) {
            self.check();
        }
    }

    pub fn use_file(&mut self, path: &Path, new: bool) -> Reply {
        if new {
            if let Err(e) = Sync::create(path) {
                return warn(format!("Not used: {e}."));
            }
        } else if let Err(e) = Sync::look(path) {
            return warn(format!("Not used: {e}."));
        }
        self.settings.file = Some(path.into());
        self.sync = Sync::new(Some(path.into()));
        self.check();
        let s = format!("notes file: {}", path.display());
        self.save_settings(s)
    }

    /// The file stays where it is, and so do the notes on this computer.
    pub fn forget_file(&mut self) -> Reply {
        self.settings.file = None;
        self.sync = Sync::new(None);
        self.save_settings("no longer using a notes file. Everything is still on this computer".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Desk(State, PathBuf);
    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    fn desk(name: &str) -> Desk {
        let d = std::env::temp_dir().join(format!("cli-desktop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Desk(State::open(&d).unwrap(), d)
    }

    #[test]
    fn answers_like_the_launcher() {
        let mut d = desk("answers");
        for (q, want) in [
            ("task order plate", "task added: order plate"),
            ("note check welds", "saved: check welds"),
            ("2400/3", "= 800"),
            ("25.4mm in", "1 in"),
            ("2+", "That sum is not complete."),
            ("note del 4", "There is no note 4."),
            ("note del 0", "There is no note 0."),
            ("note del 1", "deleted: check welds"),
            ("undo", "undone: deleted note"),
            ("weight", "Use: weight 2400x1200x6, then steel, stainless or alu, and a quantity if you like"),
            ("torch", "torch only works on the phone."),
            ("sync", "No notes file is chosen. Type options."),
        ] {
            assert_eq!(d.0.run(q).text, want, "{q}");
        }
        let v = d.0.view();
        assert_eq!((v.tasks.len(), v.notes.len(), v.answers.len()), (1, 1, 2));
        assert_eq!(v.status, "kept on this computer only");
        assert_eq!(d.0.run("plate").show, Some("find"));
        let again = State::open(&d.1).unwrap().view();
        assert_eq!((again.tasks.len(), again.notes.len()), (1, 1), "still there after a restart");
    }

    #[test]
    fn choosing_a_file() {
        let mut d = desk("file");
        d.0.run("task mine");
        let f = d.1.join("cli-notes.json");
        std::fs::write(&f, "my shopping list").unwrap();
        assert_eq!(d.0.use_file(&f, false).text, "Not used: that file is not a notes file.");
        assert!(d.0.use_file(&f, true).text.contains("already"));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "my shopping list");
        std::fs::remove_file(&f).unwrap();
        assert!(!d.0.use_file(&f, true).warn);
        assert!(std::fs::read_to_string(&f).unwrap().contains("mine"));
        assert_eq!(State::open(&d.1).unwrap().sync.file(), Some(f.as_path()));
        d.0.forget_file();
        assert!(f.exists() && d.0.view().tasks.len() == 1);
    }
}
