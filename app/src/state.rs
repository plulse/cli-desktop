//! Everything the windows show, and what each command does. No windows in here.
use crate::notice::{Kind, Notice};
use crate::open::{self, Program, Target};
use crate::settings::Settings;
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeDelta, TimeZone, Timelike};
use cli_core::cmd::{self, Cmd};
use cli_core::due::{Due, Plan};
use cli_core::notes::{self, Book, Item};
use cli_core::past;
use cli_core::streak::{Streak, Week};
use cli_core::sync::{State as Saved, Store, Sync};
use cli_core::when;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HELP: &str = "\
task <text>, tasks
task <text> fri 2pm         with when it is due
task <text> every fri 2pm   to repeat it
task <text> every mon wed   on chosen days
task <text> 5 times a week  on any days
note <text>, notes, note del 1
<words>, #tag               look for them
undo                        the last change
today, tomorrow             what is due
remind 3pm <what>, reminders
done, done week             what you ticked
did gym yesterday           if you forgot to tick it, also did gym fri
did, did gym                choose what, or which day
week                        weekly review: done, overdue, next
streak, streak gym          how many in a row
timer 10, timer off
event fri 2pm <what>        for your calendar
2400/3                      work out a sum
25.4mm in                   convert units
weight 2400x1200x6          plate, in mm
310ub40.4 6m x4             steel by the metre: ub, uc, pfc
100x50x3 rhs 6m             also shs, chs, ea, ua, flat
tap m12, bolt m12           drill, spanner and hole
tap 1/2 unc                 or unf, and bolt 1/2
open <program, folder or site>, web <search>
alias <word> = <program>, unalias <word>
routine <word> = <command>, <command>
routines, routine del <word>
shortcut ctrl+alt+t = <command>, shortcuts
save                        the text selected in another program
export text, word or csv
box clock off               on, off, left, right, up, down
panel                       tasks at the edge of the screen
panel left, right, front, back
background black, green, colour or image
brightness 12               of the picture, 0 to 100
size 120                    text size
transparency 20             see the desktop behind
sync                        check the notes file now
update                      get the newest version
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
    pub programs: Vec<Program>,
    /// What to say about a newer version, if there is one.
    pub update: Option<String>,
}

#[derive(Serialize)]
pub struct Row {
    id: String,
    text: String,
    /// Shown as ticked. One that repeats is, for the rest of the day, or until next week once its target is reached.
    done: bool,
    /// Goes when the ticked ones are cleared.
    over: bool,
    pinned: bool,
    /// When it is due, in words.
    due: Option<String>,
    late: bool,
    repeats: bool,
    tags: Vec<String>,
    /// The days it was ticked, as far back as can be marked.
    days: Vec<String>,
}

/// A day that a task can be marked for, if that was forgotten.
#[derive(Serialize)]
pub struct Day {
    day: String,
    /// "fri 25"
    name: String,
    /// "yesterday", or "fri 25 dec"
    words: String,
}

/// What the tasks box should offer, to choose what was done or on which day.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Pick {
    /// None to ask which day.
    day: Option<String>,
    words: String,
    ids: Vec<String>,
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
    tags: Vec<String>,
    /// The seven days before today, oldest first.
    past: Vec<Day>,
    update: Option<String>,
    version: &'static str,
}

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    pub warn: bool,
    /// What the main window should show: tasks, notes, options, help, find, or did.
    pub show: Option<&'static str>,
    /// For did.
    pub pick: Option<Pick>,
    /// Notes or tasks were changed, so the quick prompt has done its job.
    pub done: bool,
    pub quit: bool,
    /// What the windows still have to do about it.
    #[serde(skip)]
    pub acts: Vec<Act>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Open(Target),
    /// A calendar file to hand to the calendar program.
    Calendar(String),
    /// Choose a picture, for a background of this kind.
    Picture(String),
    Export(String),
    Panel,
    Shortcuts,
    Save,
}

pub fn here() -> NaiveDateTime {
    Local::now().naive_local()
}
fn local(at: i64) -> NaiveDateTime {
    DateTime::from_timestamp_millis(at).unwrap_or_default().with_timezone(&Local).naive_local()
}
/// A time that is skipped when the clocks go forward counts as an hour later.
fn millis(t: NaiveDateTime) -> i64 {
    let at = |t| Local.from_local_datetime(&t).earliest();
    at(t).or_else(|| at(t + TimeDelta::hours(1))).map_or(0, |t| t.timestamp_millis())
}
fn minute(t: NaiveDateTime) -> NaiveDateTime {
    t.with_second(0).and_then(|t| t.with_nanosecond(0)).unwrap_or(t)
}
fn stamp(t: NaiveDateTime) -> String {
    t.format("%a %H:%M").to_string().to_lowercase()
}
/// "due today 14:00", "every day, due today", or "every day, next tomorrow" for one that has been ticked for today, or
/// "3/5 this week" with a target. That one says when it is due only if it can't wait or was moved.
fn due_words(i: &Item, now: NaiveDateTime) -> Option<String> {
    let due = i.when(now.date()).filter(|_| !i.done)?;
    if let Some(p) = i.progress(now.date()) {
        let say = i.slot().is_some() || !i.ticked(now.date()) && due.at.date() <= now.date();
        return Some(if say { format!("{p}, {}", due.words(now)) } else { p.to_string() });
    }
    let every = i.repeat().map_or(String::new(), |r| format!("{}, ", r.words()));
    let w = due.words(now);
    Some(if i.resting(now.date()) {
        format!("{every}next {}", w.trim_start_matches("due "))
    } else {
        every + &w
    })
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
fn act(text: impl Into<String>, a: Act) -> Reply {
    Reply {
        text: text.into(),
        // The quick prompt can go, since something else opens.
        done: matches!(a, Act::Open(_) | Act::Calendar(_)),
        acts: vec![a],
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
            programs: vec![],
            update: None,
        })
    }

    pub fn view(&self) -> View {
        let now = here();
        let rows = |note| {
            notes::live(&self.book.items, note)
                .into_iter()
                .map(|i| Row {
                    id: i.id.clone(),
                    text: i.text.clone(),
                    done: i.ticked(now.date()),
                    over: i.done,
                    pinned: i.pinned(),
                    due: due_words(i, now),
                    late: !i.done && i.when(now.date()).is_some_and(|d| d.late(now)),
                    repeats: i.repeat().is_some(),
                    tags: notes::tags(&i.text).into_iter().collect(),
                    days: {
                        let l = i.days(|at| local(at).date()).into_iter();
                        l.filter(|d| (now.date() - *d).num_days() < 100).map(|d| d.to_string()).collect()
                    },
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
            tags: {
                let l = self.book.items.iter().filter(|i| !i.gone && !i.done);
                let l: BTreeSet<String> = l.flat_map(|i| notes::tags(&i.text)).collect();
                l.into_iter().collect()
            },
            past: {
                let day = |n| {
                    let d = now.date() - TimeDelta::days(n);
                    Day {
                        day: d.to_string(),
                        name: d.format("%a %-d").to_string().to_lowercase(),
                        words: past::words(d, now.date()),
                    }
                };
                (1..=7).rev().map(day).collect()
            },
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
        match self.understand(q) {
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
                let p = Plan::split(&t, here());
                self.edit_book(|b, now| b.add_task(&p, now));
                let when = p.words(here());
                done(format!("task added: {}{}{when}", p.text, if when.is_empty() { "" } else { ", " }))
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
            Cmd::Brightness(n) => {
                self.settings.brightness = n;
                let when = if self.settings.background == "black" {
                    ", once you have a picture background"
                } else {
                    ""
                };
                self.save_settings(format!("picture brightness {n}%{when}"))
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
            Cmd::Find(s) if s.is_empty() => Reply::default(),
            Cmd::Find(s) => {
                if self.knows(&s) {
                    show("find")
                } else {
                    self.open_it(&s)
                }
            }
            Cmd::Open(s) => self.open_it(&s),
            Cmd::Web(s) => act(format!("looking for {s}"), Act::Open(open::search(&s))),
            Cmd::Timer(n) => {
                self.settings.timer = now() + (n * 60_000.0) as i64;
                self.settings.timer_rang = false;
                let n = format!("{n:.2}");
                self.save_settings(format!("timer set for {} min", n.trim_end_matches('0').trim_end_matches('.')))
            }
            Cmd::TimerOff => {
                self.settings.timer = 0;
                self.save_settings("timer off".into())
            }
            Cmd::Remind(s) => match when::read_time(&s, here()) {
                Some((at, what)) if !what.trim().is_empty() => {
                    // On a whole minute, and never early.
                    let whole = minute(at);
                    let at = if whole < at { whole + TimeDelta::minutes(1) } else { whole };
                    let text = format!("{}: {what}", stamp(at));
                    let p = Plan {
                        text: what,
                        due: Some(Due { at, timed: true }),
                        repeat: None,
                    };
                    self.edit_book(|b, now| b.add_task(&p, now));
                    if self.settings.due_alerts {
                        done(text)
                    } else {
                        warn(format!(
                            "{text}\nIt won't ring, because notifications for tasks are off. Turn them on in the options."
                        ))
                    }
                }
                _ => warn(format!("Use: {}", cmd::REMIND)),
            },
            Cmd::Reminders => {
                let t = here();
                let l = notes::live(&self.book.items, false).into_iter().filter(|i| !i.done);
                let mut l: Vec<(Due, &Item)> = l.filter_map(|i| Some((i.due().filter(|d| d.timed)?, i))).collect();
                l.sort_by_key(|(d, _)| d.at);
                let line = |(d, i): &(Due, &Item)| {
                    let far = d.at.date() > t.date() + TimeDelta::days(6);
                    let when = if far {
                        d.at.format("%-d %b %H:%M").to_string().to_lowercase()
                    } else {
                        stamp(d.at)
                    };
                    format!("{when} {}{}", i.text, if d.late(t) { "  overdue" } else { "" })
                };
                say(if l.is_empty() {
                    "No reminders. Type remind 3pm <what>.".into()
                } else {
                    l.iter().map(line).collect::<Vec<_>>().join("\n")
                })
            }
            Cmd::Done(which) => {
                let today = here().date();
                let monday = today - TimeDelta::days(today.weekday().num_days_from_monday().into());
                let (from, to) = match which {
                    "yesterday" => (today - TimeDelta::days(1), today - TimeDelta::days(1)),
                    "week" => (monday, today),
                    "last week" => (monday - TimeDelta::days(7), monday - TimeDelta::days(1)),
                    "month" => (today.with_day(1).unwrap_or(today), today),
                    _ => (today, today),
                };
                let all = notes::done(&self.book.items, from, to, |at| local(at).date());
                if all.is_empty() {
                    let this = if which == "week" || which == "month" { "this " } else { "" };
                    return say(format!("Nothing ticked {this}{which}."));
                }
                let day = |(d, l): (&NaiveDate, &Vec<&str>)| format!("{}\n[x] {}", d.format("%a %-d %b").to_string().to_lowercase(), l.join("\n[x] "));
                say(all.iter().map(day).collect::<Vec<_>>().join("\n"))
            }
            Cmd::Streak(s) => self.streak(&s),
            Cmd::Did(s) => self.did(&s),
            Cmd::Week => {
                let t = here();
                say(Week::of(&self.book.items, t, |at| local(at).date()).text(t))
            }
            Cmd::Agenda { tomorrow } => self.agenda(tomorrow),
            Cmd::Event(s) => {
                let t = here();
                let Some(e) = when::read(&s, t) else {
                    return warn(format!("Use: {}", cmd::EVENT));
                };
                let day = e.start.format("%a %-d %b").to_string().to_lowercase();
                let time = match e.end {
                    Some(end) => format!("{} to {}", e.start.format("%H:%M"), end.format("%H:%M")),
                    None => "all day".into(),
                };
                let utc = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
                let file = when::calendar(&e, &format!("{}@cli-desktop", now()), &utc);
                act(format!("{day}, {time}: {}\nSave it in the calendar.", e.what), Act::Calendar(file))
            }
            Cmd::Routines => {
                let l: Vec<String> = self.settings.routines.keys().map(|w| format!("{w}: {}", self.steps(w))).collect();
                say(if l.is_empty() {
                    "No routines yet. One word can run several commands:\nroutine <word> = <command>, <command>".into()
                } else {
                    l.join("\n")
                })
            }
            Cmd::ShowRoutine(w) if self.settings.routines.contains_key(&w) => say(format!("{w} runs: {}", self.steps(&w))),
            Cmd::ShowRoutine(w) => warn(format!("There is no routine {w}. Use: {}", cmd::ROUTINE)),
            Cmd::DeleteRoutine(w) => match self.settings.routines.remove(&w) {
                Some(_) => self.save_settings(format!("deleted routine {w}")),
                None => warn(format!("There is no routine {w}.")),
            },
            Cmd::NewRoutine(w, l) => self.new_routine(w, l),
            Cmd::RunRoutine(w) => self.run_routine(&w),
            Cmd::Alias(w, what) => {
                if !matches!(self.understand(&w), Cmd::Find(_)) && !self.settings.aliases.contains_key(&w) {
                    return warn(format!("{w} already does something. Pick another word."));
                }
                let Some(t) = self.target(&what) else {
                    return warn(format!("Not found: {what}"));
                };
                let text = format!("{w} now opens {}", t.words());
                self.settings.aliases.insert(w, what);
                self.save_settings(text)
            }
            Cmd::Unalias(w) => match self.settings.aliases.remove(&w) {
                Some(_) => self.save_settings(format!("removed {w}")),
                None => warn(format!("There is no alias {w}.")),
            },
            Cmd::Shortcuts => {
                let l: Vec<String> = self.settings.shortcuts.iter().map(|(k, c)| format!("{k}: {c}")).collect();
                say(if l.is_empty() {
                    format!("No shortcuts yet. Use: {}", cmd::SHORTCUT)
                } else {
                    l.join("\n")
                })
            }
            Cmd::NewShortcut(k, c) => {
                if ["ctrl+a", "ctrl+c", "ctrl+v", "ctrl+x", "ctrl+z", "ctrl+alt+space"].contains(&k.as_str()) {
                    return warn(format!("{k} already does something. Pick another."));
                }
                if let Some(wrong) = self.wrong(&c) {
                    return warn(wrong);
                }
                let text = format!("{k} runs: {c}");
                self.settings.shortcuts.insert(k, c);
                Reply {
                    acts: vec![Act::Shortcuts],
                    ..self.save_settings(text)
                }
            }
            Cmd::DeleteShortcut(k) => match self.settings.shortcuts.remove(&k) {
                Some(_) => Reply {
                    acts: vec![Act::Shortcuts],
                    ..self.save_settings(format!("deleted shortcut {k}"))
                },
                None => warn(format!("There is no shortcut {k}.")),
            },
            Cmd::Background(m) if m == "image" => {
                let kind = if self.settings.background == "black" {
                    "green".into()
                } else {
                    self.settings.background.clone()
                };
                act("", Act::Picture(kind))
            }
            Cmd::Background(m) if m != "black" && self.settings.picture == 0 => act("", Act::Picture(m)),
            Cmd::Background(m) => {
                let text = format!("background {m}");
                self.settings.background = m;
                self.save_settings(text)
            }
            Cmd::Panel(w) => {
                let p = &mut self.settings.panel;
                match w.as_str() {
                    "" => p.on = !p.on,
                    "on" | "off" => p.on = w == "on",
                    "left" | "right" => (p.on, p.left) = (true, w == "left"),
                    _ => (p.on, p.back) = (true, w == "back"),
                }
                let text = match (p.on, p.back) {
                    (false, _) => "panel off".into(),
                    (_, back) => {
                        format!(
                            "panel on the {}, {} other windows",
                            if p.left { "left" } else { "right" },
                            if back { "under" } else { "over" }
                        )
                    }
                };
                Reply {
                    acts: vec![Act::Panel],
                    ..self.save_settings(text)
                }
            }
            Cmd::Export(k) => act("", Act::Export(k)),
            Cmd::Save => act("", Act::Save),
        }
    }

    /// A command, with the user's own words for things read too.
    fn understand(&self, q: &str) -> Cmd {
        let w = q.trim().to_lowercase();
        if self.settings.routines.contains_key(&w) {
            return Cmd::RunRoutine(w);
        }
        match self.settings.aliases.get(&w) {
            Some(a) => Cmd::Open(a.clone()),
            None => cmd::parse(q),
        }
    }

    /// Whether some note or task has every one of these words.
    fn knows(&self, s: &str) -> bool {
        let l = s.to_lowercase();
        let has = |i: &Item| l.split_whitespace().all(|w| i.text.to_lowercase().contains(w));
        self.book.items.iter().any(|i| !i.gone && has(i))
    }

    /// What to look for in the notes and tasks, if this is not a command.
    pub fn searched(&self, q: &str) -> Option<String> {
        match self.understand(q) {
            Cmd::Find(s) if !s.is_empty() => Some(s),
            _ => None,
        }
    }

    /// What to show while typing, for anything that can be worked out without changing something, and whether it is
    /// an answer to keep.
    pub fn preview(&self, q: &str) -> Option<(String, bool)> {
        let cmd = self.understand(q);
        let answer = matches!(cmd, Cmd::Say(_) | Cmd::Sum(_));
        let text = match cmd {
            Cmd::Task(t) => Some(Plan::split(&t, here()).words(here())).filter(|w| !w.is_empty()),
            Cmd::Did(s) => past::split(&s, here().date()).1.map(|d| past::words(d, here().date())),
            Cmd::Open(s) => self.target(&s).map(|t| format!("open {}", t.words())),
            Cmd::RunRoutine(w) => Some(format!("runs: {}", self.steps(&w))),
            Cmd::Say(_) | Cmd::Sum(_) => cmd::preview(q),
            Cmd::Find(s) if s.len() > 1 && !self.knows(&s) => self.target(&s).map(|t| format!("open {}", t.words())),
            _ => None,
        };
        text.map(|t| (t, answer))
    }

    fn target(&self, s: &str) -> Option<Target> {
        let s = self.settings.aliases.get(&s.to_lowercase()).map_or(s, String::as_str);
        open::find(s, &self.programs, std::env::home_dir().as_deref())
    }

    fn open_it(&self, s: &str) -> Reply {
        match self.target(s) {
            Some(t) => act(format!("opening {}", t.words()), Act::Open(t)),
            None => warn(format!("Not found: {s}. Try help.")),
        }
    }

    /// What is due that day. Today's has the overdue ones first.
    fn agenda(&self, tomorrow: bool) -> Reply {
        let (word, t) = (if tomorrow { "tomorrow" } else { "today" }, here());
        let day = t.date() + TimeDelta::days(tomorrow.into());
        let mut l: Vec<(Due, &Item)> = notes::live(&self.book.items, false)
            .into_iter()
            // What was ticked today can be due again tomorrow.
            .filter(|i| !i.done && (tomorrow || !i.ticked(t.date())))
            .filter_map(|i| Some((i.when(t.date())?, i)))
            .filter(|(d, _)| d.at.date() == day || !tomorrow && d.at.date() < day)
            .collect();
        l.sort_by_key(|(d, _)| d.at);
        if l.is_empty() {
            return say(format!("Nothing on {word}."));
        }
        let line = |(d, i): &(Due, &Item)| {
            let when = if d.late(t) {
                "overdue".into()
            } else if d.timed {
                d.at.format("%H:%M").to_string()
            } else {
                "due".into()
            };
            format!("[ ] {}  {when}", i.short(t.date()))
        };
        say(format!("{word}\n{}", l.iter().map(line).collect::<Vec<_>>().join("\n")))
    }

    /// One repeating task with its last weeks, or a line for each if there are several.
    fn streak(&self, words: &str) -> Reply {
        let today = here().date();
        let open: Vec<&Item> = notes::live(&self.book.items, false).into_iter().filter(|i| !i.done).collect();
        let mut named: Vec<&Item> = open.iter().copied().filter(|i| notes::matches(&i.text, words)).collect();
        let whole = |i: &Item| i.text.to_lowercase() == words.to_lowercase();
        if named.iter().any(|i| whole(i)) {
            named.retain(|i| whole(i));
        }
        let of = |i: &&Item| Some((i.text.clone(), i.repeat()?.words(), Streak::of(i, today, |at| local(at).date())?));
        let l: Vec<(String, String, Streak)> = named.iter().filter_map(of).collect();
        match (&l[..], named.first()) {
            ([], Some(i)) if !words.is_empty() => warn(format!("{} doesn't repeat, so it has no streak.", i.text)),
            ([], _) if words.is_empty() || open.iter().all(|i| i.repeat().is_none()) => say("No task repeats yet. Type task <what> every mon wed fri."),
            ([], _) => warn(format!("No repeating task has {words}.")),
            ([(text, every, s)], _) => {
                let mut lines = vec![format!("{text}, {every}"), s.words()];
                if !s.none() {
                    lines.push("        m t w t f s s".into());
                    lines.extend(
                        s.weeks(today)
                            .iter()
                            .map(|(d, w)| format!("{:>6}  {w}", d.format("%-d %b").to_string().to_lowercase())),
                    );
                    lines.push(s.key().into());
                }
                say(lines.join("\n"))
            }
            (l, _) => say(l.iter().map(|(text, _, s)| format!("{text}: {}", s.short())).collect::<Vec<_>>().join("\n")),
        }
    }

    /// Marks what was done on an earlier day and forgotten. Without a day it asks which, and without a task it offers all.
    fn did(&mut self, s: &str) -> Reply {
        let today = here().date();
        let (what, day) = past::split(s, today);
        let day = if what.is_empty() { day.or(today.pred_opt()) } else { day };
        let days = |i: &Item| i.days(|at| local(at).date());
        let all = notes::live(&self.book.items, false);
        let l: Vec<&Item> = if what.is_empty() {
            all.into_iter().filter(|i| !i.done || day.is_some_and(|d| days(i).contains(&d))).collect()
        } else {
            let named = |open: bool| {
                let mut l: Vec<&Item> = all.iter().copied().filter(|i| !(open && i.done) && notes::matches(&i.text, &what)).collect();
                let whole = |i: &Item| i.text.to_lowercase() == what.to_lowercase();
                if l.iter().any(|i| whole(i)) {
                    l.retain(|i| whole(i));
                }
                l
            };
            // One that was ticked for good is only looked for if nothing else fits.
            Some(named(true)).filter(|l| !l.is_empty()).unwrap_or_else(|| named(false))
        };
        if l.is_empty() {
            return say(if what.is_empty() {
                "No tasks to mark.".into()
            } else {
                format!("No task has {what}.")
            });
        }
        if let ([i], Some(day), false) = (&l[..], day, what.is_empty()) {
            let (id, text, on) = (i.id.clone(), i.text.clone(), past::words(day, today));
            if days(i).contains(&day) || day == today && i.ticked(today) {
                return say(format!("{text} is already marked as done {on}."));
            }
            self.change("did", &id, &day.to_string());
            let i = self.book.items.iter().find(|i| i.id == id);
            let far = i.and_then(|i| i.progress(today)).map_or(String::new(), |p| format!(", {p}"));
            return Reply {
                done: true,
                ..say(format!("{text} done {on}{far}"))
            };
        }
        if !self.settings.columns.iter().flatten().any(|b| b == "tasks") {
            return warn("The tasks box is off, and that is where to choose. Type box tasks on.");
        }
        let words = day.map_or(String::new(), |d| past::words(d, today));
        let ids = l.iter().map(|i| i.id.clone()).collect();
        Reply {
            pick: Some(Pick {
                day: day.map(|d| d.to_string()),
                words,
                ids,
            }),
            ..show("did")
        }
    }

    fn steps(&self, w: &str) -> String {
        let l = self.settings.routines.get(w).cloned().unwrap_or_default();
        l.join(if l.iter().any(|s| s.contains(',')) { "; " } else { ", " })
    }

    /// Why something can't be run later on, so that the user can put it right now.
    fn wrong(&self, q: &str) -> Option<String> {
        match self.understand(q) {
            Cmd::Usage(u) => Some(format!("{q} needs more. Use: {u}")),
            Cmd::PhoneOnly(w) => Some(format!("{w} only works on the phone.")),
            Cmd::Open(s) | Cmd::Find(s) if self.target(&s).is_none() => {
                Some(format!("Not found: {q}. If a command has a comma in it, put ; between the commands."))
            }
            _ => None,
        }
    }

    fn new_routine(&mut self, w: String, l: Vec<String>) -> Reply {
        let taken = !matches!(cmd::parse(&w), Cmd::Find(_)) || self.settings.aliases.contains_key(&w);
        if taken || self.programs.iter().any(|p| p.name.eq_ignore_ascii_case(&w)) {
            return warn(format!("{w} already does something. Pick another word."));
        }
        for q in &l {
            let another = matches!(
                self.understand(q),
                Cmd::RunRoutine(_) | Cmd::NewRoutine(..) | Cmd::DeleteRoutine(_) | Cmd::ShowRoutine(_)
            );
            if another || q.to_lowercase() == w {
                return warn(format!("A routine can't use another routine: {q}"));
            }
            if let Some(why) = self.wrong(q) {
                return warn(why);
            }
        }
        self.settings.routines.insert(w.clone(), l);
        let text = format!("{w} runs: {}", self.steps(&w));
        self.save_settings(text)
    }

    /// Runs each command, and gives the answers under each other.
    fn run_routine(&mut self, w: &str) -> Reply {
        let mut all = say(w);
        for q in self.settings.routines.get(w).cloned().unwrap_or_default() {
            let r = match self.understand(&q) {
                Cmd::RunRoutine(_) => warn(format!("{q} is a routine, so it was left out.")),
                // The words may be in a note by now, but the program was meant.
                Cmd::Find(s) => self.open_it(&s),
                _ => self.run(&q),
            };
            if !r.text.is_empty() {
                all.text.push('\n');
                all.text.push_str(&r.text);
            }
            all.warn |= r.warn;
            all.quit |= r.quit;
            all.show = r.show.or(all.show);
            all.pick = r.pick.or(all.pick);
            all.acts.extend(r.acts);
        }
        all
    }

    /// Changes one note or task. Gives back whether it did, and what to say about it.
    pub fn change(&mut self, what: &str, id: &str, text: &str) -> (bool, String) {
        let t = here();
        if what == "due" {
            let clear = text.trim().is_empty() || text.trim().eq_ignore_ascii_case("none");
            let p = Plan::typed(text, t);
            if p.is_none() && !clear {
                return (false, "Try fri 2pm, every fri, 3 times a week or none.".into());
            }
            let p = if clear { None } else { p };
            return (self.edit_book(|b, now| b.plan(id, p.as_ref(), now)), String::new());
        }
        if what == "did" {
            // Later days can't be marked, and today is ticked as usual.
            let Some(day) = text.parse::<NaiveDate>().ok().filter(|d| *d <= t.date()) else {
                return (false, String::new());
            };
            let done = self.edit_book(|b, now| {
                if day == t.date() {
                    b.tick(id, now, t)
                } else {
                    b.mark(id, day, now, |at| local(at).date())
                }
            });
            return (done, String::new());
        }
        let done = self.edit_book(|b, now| match what {
            "tick" => b.tick(id, now, t),
            "delete" => b.delete(id, now),
            "edit" => b.edit(id, text, now),
            "clear" => b.clear_ticked(now, |at| local(at).date()),
            "pin" => b.pin(id, now),
            "up" => b.shift(id, -1, now, t.date()),
            "down" => b.shift(id, 1, now, t.date()),
            _ => false,
        });
        let i = self.book.items.iter().find(|i| i.id == id && what == "tick");
        let next = i.filter(|i| !i.done && i.resting(t.date())).and_then(|i| match i.progress(t.date()) {
            Some(p) => Some(p.to_string()),
            None => Some(format!("next {}", i.due()?.words(t).trim_start_matches("due "))),
        });
        (done, next.map_or(String::new(), |n| format!("done, {n}")))
    }

    /// Whatever has come due since the last time. One that was missed while the computer was off comes up now.
    pub fn ring(&mut self) -> Vec<Notice> {
        let t = now();
        let mut l = vec![];
        let alert = |title: &str, body: &str| Notice {
            title: title.into(),
            body: body.into(),
            kind: Kind::Alert,
        };
        let s = &mut self.settings;
        if s.timer > 0 && s.timer <= t && !s.timer_rang {
            s.timer_rang = true;
            l.push(alert("Timer done", ""));
        }
        let before = (s.due_seen, s.due_rung.len());
        if s.due_seen == 0 {
            s.due_seen = t;
        }
        if s.due_alerts {
            let mut open = BTreeSet::new();
            for i in notes::live(&self.book.items, false) {
                let Some(d) = i.due().filter(|d| d.timed && !i.done) else { continue };
                let (at, name) = (millis(d.at), format!("{}|{d}", i.id));
                // One that was last changed after it was due was already late then, so it stays quiet.
                if at > s.due_seen && at <= t && i.changed < at && s.due_rung.insert(name.clone()) {
                    l.push(Notice {
                        title: i.text.clone(),
                        body: if t - at < 5 * 60_000 { "due now".into() } else { d.words(here()) },
                        kind: Kind::Due(i.id.clone(), d.to_string()),
                    });
                }
                open.insert(name);
            }
            s.due_rung.retain(|n| open.contains(n));
        }
        if !l.is_empty() || before != (s.due_seen, s.due_rung.len()) {
            self.save_settings(String::new());
        }
        l
    }

    /// A button on a notification. If the task has changed since, for example on the phone, it is left alone.
    pub fn pressed(&mut self, id: &str, due: &str, what: &str) {
        let same = |i: &Item| i.id == id && !i.gone && !i.done && i.due().is_some_and(|d| d.to_string() == due);
        let Some(i) = self.book.items.iter().find(|i| same(i)) else { return };
        if what == "done" {
            // One with a target may have been ticked today already, and ticking it again would take that back.
            if !i.resting(here().date()) {
                self.change("tick", id, "");
            }
        } else if what == "later" {
            let at = here() + TimeDelta::hours(1);
            let p = Plan {
                text: String::new(),
                due: Some(Due { at: minute(at), timed: true }),
                repeat: None,
            };
            self.edit_book(|b, now| b.plan(id, Some(&p), now));
        }
    }

    pub fn alerts(&mut self, on: bool) {
        self.settings.due_alerts = on;
        // Not for everything that came due while it was off.
        self.settings.due_seen = now();
        self.save_settings(String::new());
    }

    pub fn picture(&mut self, kind: &str) -> Reply {
        self.settings.picture = now();
        self.settings.background = kind.into();
        self.save_settings(format!("background {kind}"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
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
            ("tap", "Use: tap m12, tap m12x1.5, tap 1/2 unc or tap 10-32. M3 to M36, #4 to 1 1/2 in"),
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
    fn due_and_repeating() {
        let mut d = desk("due");
        assert_eq!(d.0.run("task sweep #shop every day").text, "task added: sweep #shop, every day, due today");
        d.0.run("task bolts tomorrow");
        let id = |d: &Desk, n: usize| d.0.view().tasks[n].id.clone();
        let sweep = id(&d, 0);
        assert_eq!(d.0.run("today").text, "today\n[ ] sweep #shop, every day  due");
        assert_eq!(d.0.run("tomorrow").text, "tomorrow\n[ ] bolts  due");
        assert_eq!(d.0.change("tick", &sweep, ""), (true, "done, next tomorrow".into()));
        let v = d.0.view();
        let last = v.tasks.last().unwrap();
        assert!(last.done && !last.over && last.due.as_deref() == Some("every day, next tomorrow"));
        assert_eq!(v.tags, ["#shop"]);
        assert_eq!(d.0.run("today").text, "Nothing on today.");
        assert!(!d.0.change("due", &sweep, "nonsense").0);
        assert!(d.0.change("due", &sweep, "none").0 && !d.0.view().tasks.iter().any(|t| t.repeats));
    }

    /// Ticked every day but one, up to yesterday.
    fn gym(d: &mut Desk) {
        let t = here();
        let start = (t - TimeDelta::days(9)).date();
        let p = Plan {
            text: "gym".into(),
            due: Some(Due::day(start)),
            repeat: Some(cli_core::due::Repeat::Days(1)),
        };
        d.0.edit_book(|b, now| b.add_task(&p, now));
        let id = d.0.book.items.last().unwrap().id.clone();
        for n in [9, 8, 7, 6, 4, 3, 2, 1] {
            assert!(d.0.edit_book(|b, now| b.tick(&id, now, t - TimeDelta::days(n))));
        }
    }

    #[test]
    fn streaks() {
        let mut d = desk("streak");
        assert_eq!(d.0.run("streak").text, "No task repeats yet. Type task <what> every mon wed fri.");
        gym(&mut d);
        d.0.run("task order plate");
        let s = d.0.run("streak gym").text;
        assert!(s.starts_with("gym, every day\n4 in a row, best 4\n        m t w t f s s\n"), "{s}");
        assert_eq!(s.lines().count(), 9);
        let marks = |c| s.lines().skip(3).take(5).map(|l| l[8..].matches(c).count()).sum::<usize>();
        assert_eq!((marks('x'), marks('-'), marks('o')), (8, 1, 1), "{s}");
        assert_eq!(d.0.run("streak").text, s, "the only one");
        assert_eq!(d.0.run("streak plate").text, "order plate doesn't repeat, so it has no streak.");
        assert_eq!(d.0.run("streak swim").text, "No repeating task has swim.");
        d.0.run("task gym bag wash every week");
        assert_eq!(d.0.run("streak").text, "gym: 4 in a row\ngym bag wash: not ticked yet");
        assert_eq!(d.0.run("streak bag").text, "gym bag wash, every week\nnot ticked yet");
        assert!(d.0.run("streak Gym").text.starts_with("gym, every day"), "the whole name wins");
    }

    #[test]
    fn targets() {
        let mut d = desk("targets");
        let t = here();
        assert_eq!(d.0.run("task gym, 5 times a week").text, "task added: gym, 5 times a week");
        assert_eq!(d.0.preview("task x twice a month"), Some(("2 times a month".into(), false)));
        let id = d.0.book.items[0].id.clone();
        let due = |d: &Desk| d.0.view().tasks.iter().find(|t| t.text == "gym").unwrap().due.clone().unwrap();
        assert!(due(&d).starts_with("0/5 this week"));
        assert_eq!(d.0.change("tick", &id, ""), (true, "done, 1/5 this week".into()));
        let v = d.0.view();
        assert!(v.tasks[0].done && !v.tasks[0].over && !v.tasks[0].late && due(&d) == "1/5 this week");
        assert_eq!(d.0.change("tick", &id, ""), (true, String::new()));
        assert!(due(&d).starts_with("0/5 this week"));

        // Two of the last four weeks fell short.
        let monday = t - TimeDelta::days(t.weekday().num_days_from_monday().into());
        for (week, days) in [(4, 5), (3, 4), (2, 5), (1, 6)] {
            for n in 0..days {
                assert!(d.0.edit_book(|b, now| b.tick(&id, now, monday - TimeDelta::weeks(week) + TimeDelta::days(n))));
            }
        }
        let s = d.0.run("streak gym").text;
        assert!(
            s.starts_with("gym, 5 times a week\n2 weeks in a row, best 2, 0/5 this week\n        m t w t f s s\n"),
            "{s}"
        );
        assert!(s.contains("  x x x x . . .  4/5\n") && s.ends_with("  0/5\nx done"), "{s}");
        d.0.run("task sauna once a week");
        assert_eq!(d.0.run("streak").text, "gym: 2 weeks in a row\nsauna: not ticked yet");
        d.0.run("task swim 7 times a week");
        let swim = d.0.book.items.iter().find(|i| i.text == "swim").unwrap().id.clone();
        d.0.change("tick", &swim, "");
        assert!(d.0.run("streak").text.ends_with("\nswim: 1/7 this week"));
        assert!(d
            .0
            .run("streak swim")
            .text
            .starts_with("swim, 7 times a week\n1/7 this week, no full week yet\n"));
        let week = d.0.run("week").text;
        assert!(week.contains("overdue\nnothing\n") && week.contains("\n[ ] gym, 0/5 this week"), "{week}");

        // Every day of the week can't be put off, whatever day it is.
        assert!(d.0.change("due", &id, "7 times a week").0);
        d.0.change("tick", &id, "");
        assert!(!d.0.run("today").text.contains("gym"));
        let sunday = t.weekday().num_days_from_monday() == 6;
        assert_eq!(d.0.run("tomorrow").text.contains("[ ] gym "), sunday || t.weekday().num_days_from_monday() == 0);

        // Just this one at a time of its own. A notification for it can't untick it.
        assert!(d.0.change("due", &id, "tomorrow 6am").0);
        assert!(due(&d).ends_with("/7 this week, due tomorrow 06:00"), "{}", due(&d));
        let at = d.0.book.items[0].due().unwrap().to_string();
        d.0.pressed(&id, &at, "done");
        assert!(d.0.view().tasks.iter().any(|t| t.text == "gym" && t.done));
        assert!(d.0.change("due", &id, "every day").0 && due(&d) == "every day, due today");
    }

    #[test]
    fn earlier_days() {
        let mut d = desk("earlier");
        let today = here().date();
        let ago = |n| (today - TimeDelta::days(n)).to_string();
        assert_eq!(d.0.run("did").text, "No tasks to mark.");
        let p = Plan {
            text: "sweep".into(),
            due: Some(Due::day(today - TimeDelta::days(1))),
            repeat: Some(cli_core::due::Repeat::Days(1)),
        };
        d.0.edit_book(|b, now| b.add_task(&p, now));
        let sweep = d.0.book.items[0].id.clone();
        let due = |d: &Desk| d.0.book.items[0].due().unwrap().to_string();
        assert_eq!(d.0.run("did swim yesterday").text, "No task has swim.");
        assert_eq!(d.0.preview("did sweep yesterday"), Some(("yesterday".into(), false)));
        let r = d.0.run("did sweep yesterday");
        assert!((r.text.as_str(), r.done) == ("sweep done yesterday", true) && due(&d) == ago(0));
        assert_eq!(d.0.run("did sweep yesterday").text, "sweep is already marked as done yesterday.");
        assert!(d.0.run("done yesterday").text.ends_with("\n[x] sweep"));
        assert_eq!(d.0.run("undo").text, "undone: marked a task for an earlier day");
        assert!(due(&d) == ago(1) && d.0.run("done yesterday").text.starts_with("Nothing"));

        // Which day, and the same day a second time takes it away.
        let r = d.0.run("did sweep");
        let (pick, ids) = (r.pick.unwrap(), vec![sweep.clone()]);
        assert_eq!((r.show, pick.day, pick.ids), (Some("did"), None, ids));
        let v = d.0.view();
        assert_eq!(
            v.past.iter().map(|p| p.day.clone()).collect::<Vec<_>>(),
            (1..=7).rev().map(ago).collect::<Vec<_>>()
        );
        assert!(d.0.change("did", &sweep, &v.past[6].day).0 && d.0.view().tasks[0].days == [ago(1)]);
        assert!(d.0.change("did", &sweep, &ago(1)).0 && d.0.view().tasks[0].days.is_empty());
        assert!(
            !d.0.change("did", &sweep, &ago(-1)).0 && !d.0.change("did", &sweep, "soon").0,
            "not for later days"
        );

        // What was done on a day. One that was ticked for good is in the list only if that was the day.
        d.0.run("task sweep shed");
        d.0.run("task order plate");
        let shed = d.0.book.items[1].id.clone();
        d.0.change("tick", &shed, "");
        let pick = |d: &mut Desk, q: &str| d.0.run(q).pick.map(|p| (p.day.unwrap(), p.words, p.ids.len()));
        assert_eq!(pick(&mut d, "did"), Some((ago(1), "yesterday".into(), 2)));
        assert_eq!(pick(&mut d, "did today"), Some((ago(0), "today".into(), 3)));
        assert_eq!(d.0.run("did she yesterday").text, "sweep shed done yesterday", "moved from today");
        assert_eq!(pick(&mut d, "did"), Some((ago(1), "yesterday".into(), 3)));
        assert_eq!(d.0.run("did swe today").text, "sweep done today", "the one still open");
        d.0.run("task order bolts");
        assert_eq!(pick(&mut d, "did order 3 days ago").unwrap().2, 2);
        d.0.run("task gym, 5 times a week");
        assert_eq!(d.0.run("did gym today").text, "gym done today, 1/5 this week");
        d.0.run("box tasks off");
        assert!(d.0.run("did").warn);
    }

    #[test]
    fn weekly_review() {
        let mut d = desk("week");
        assert_eq!(
            d.0.run("week").text,
            "done in the last 7 days\nnothing\n\noverdue\nnothing\n\ndue in the next 7 days\nnothing"
        );
        gym(&mut d);
        d.0.run("task toolbox talk tomorrow 7am");
        d.0.run("task order plate");
        let plate = d.0.book.items.last().unwrap().id.clone();
        d.0.change("tick", &plate, "");
        d.0.change("clear", "", "");
        assert_eq!(
            d.0.run("week").text,
            "done in the last 7 days\n[x] gym, 5 times\n[x] order plate\n\noverdue\n[ ] gym, every day, yesterday\n\n\
             due in the next 7 days\n[ ] toolbox talk, tomorrow 07:00"
        );
    }

    #[test]
    fn ringing() {
        let mut d = desk("ring");
        assert!(d.0.ring().is_empty());
        d.0.settings.due_seen -= 3_600_000;
        let soon = here() - TimeDelta::minutes(2);
        let p = |text: &str, repeat| Plan {
            text: text.into(),
            due: Some(Due {
                at: soon.with_second(0).unwrap().with_nanosecond(0).unwrap(),
                timed: true,
            }),
            repeat,
        };
        let day = cli_core::due::Repeat::Days(1);
        d.0.edit_book(|b, now| b.add_task(&p("late when added", None), now));
        d.0.edit_book(|b, _| b.add_task(&p("once", None), 1) && b.add_task(&p("daily", Some(day)), 1));
        let l = d.0.ring();
        assert_eq!(l.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["once", "daily"]);
        assert!(d.0.ring().is_empty(), "only once");
        let press = |d: &mut Desk, n: usize, what| {
            let Kind::Due(id, due) = &l[n].kind else { panic!() };
            d.0.pressed(id, due, what)
        };
        press(&mut d, 1, "later");
        let v = d.0.view();
        assert!(v.tasks.iter().any(|t| t.text == "daily" && t.repeats && !t.done && !t.late));
        press(&mut d, 1, "done");
        assert!(!d.0.view().tasks.iter().any(|t| t.done), "it has changed since");
        press(&mut d, 0, "done");
        assert!(d.0.view().tasks.iter().any(|t| t.text == "once" && t.over));

        assert_eq!(d.0.run("timer 2.50").text, "timer set for 2.5 min");
        assert!(d.0.ring().is_empty());
        d.0.settings.timer = now() - 1;
        assert_eq!(d.0.ring()[0].title, "Timer done");
        assert!(d.0.ring().is_empty());
        assert!(d.0.run("remind 20m tea").text.ends_with(": tea"));
        assert!(d.0.run("reminders").text.contains(" tea"));
        assert!(
            d.0.view().tasks.iter().any(|t| t.text == "tea" && t.due.is_some()),
            "a task, so the phone gets it too"
        );
        assert!(d.0.run("done").text.ends_with("\n[x] once"));
        assert_eq!(d.0.run("done yesterday").text, "Nothing ticked yesterday.");
        d.0.change("clear", "", "");
        assert!(d.0.run("done this week").text.ends_with("\n[x] once"), "also after it was cleared away");
        d.0.alerts(false);
        assert!(d.0.run("remind 3h tea").warn);
        assert!(d.0.run("remind 6 eggs").text.starts_with("Use: remind"));
    }

    #[test]
    fn routines_words_and_shortcuts() {
        let mut d = desk("routines");
        let p = |n: &str| Program { name: n.into(), id: n.into() };
        d.0.programs = vec![p("Outlook"), p("Firefox")];
        assert_eq!(d.0.run("routine work = 1+1, outlook, today").text, "work runs: 1+1, outlook, today");
        let r = d.0.run("work");
        assert_eq!(r.text, "work\n= 2\nopening Outlook\nNothing on today.");
        assert_eq!(r.acts, [Act::Open(Target::Program(p("Outlook")))]);
        for (q, want) in [
            ("routine later = work", "A routine can't use another routine: work"),
            ("routine note = 1+1", "note already does something. Pick another word."),
            ("routine firefox = 1+1", "firefox already does something. Pick another word."),
            ("routine x = timer", "timer needs more. Use: timer <minutes>, up to 1440, or timer off"),
            ("routine x = torch", "torch only works on the phone."),
            ("alias web2 = firefox", "web2 now opens Firefox"),
            ("web2", "opening Firefox"),
            ("firefox", "opening Firefox"),
            ("nothing like it", "Not found: nothing like it. Try help."),
            ("shortcut ctrl+alt+w = work", "ctrl+alt+w runs: work"),
            ("shortcut ctrl+z = work", "ctrl+z already does something. Pick another."),
            ("shortcuts", "ctrl+alt+w: work"),
            ("shortcut del ctrl+alt+w", "deleted shortcut ctrl+alt+w"),
            (
                "event site meeting",
                "Use: event fri 2pm <what>, event 12 jan 9am-11am <what>, or event tomorrow <what> for the whole day",
            ),
            ("panel left", "panel on the left, over other windows"),
            ("panel", "panel off"),
            ("routine del work", "deleted routine work"),
        ] {
            assert_eq!(d.0.run(q).text, want, "{q}");
        }
        assert!(d.0.run("event 12 jan 2pm-4pm site meeting").text.contains("14:00 to 16:00: site meeting"));
        assert_eq!(d.0.run("background green").acts, [Act::Picture("green".into())]);
        assert!(d.0.run("brightness 70").text.ends_with("once you have a picture background"));
        assert_eq!(d.0.settings.brightness, 70);
        d.0.run("note firefox is slow");
        assert_eq!(d.0.run("firefox").show, Some("find"), "notes come before programs");
        assert_eq!(State::open(&d.1).unwrap().settings, d.0.settings);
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
