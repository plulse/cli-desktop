//! Reads what was typed. The words and their answers are the launcher's.
use crate::{calc, steel, units};

pub const PLATE: &str = "weight 2400x1200x6, then steel, stainless or alu, and a quantity if you like. \
    For a section: weight 310ub40.4 6m, or 200pfc, 100x50x3 rhs, 48.3x3.2 chs, 75x75x6 ea or 100x10 flat";
pub const TAP: &str = "tap m12, tap m12x1.5, tap 1/2 unc or tap 10-32. M3 to M36, #4 to 1 1/2 in";
pub const BOLT: &str = "bolt m12 or bolt 1/2. M3 to M36, 1/4 to 1 1/2 in";
pub const TRANSPARENCY: &str = "transparency 0 to 100";
pub const BRIGHTNESS: &str = "brightness 0 to 100";
pub const SIZE: &str = "size 70 to 200, where 100 is normal";
pub const BOX: &str = "box <name> on, off, left, right, up or down";
pub const ROUTINE: &str = "routine <word> = <command>, <command>. Use ; between them if one has a comma in it";
pub const EVENT: &str = "event fri 2pm <what>, event 12 jan 9am-11am <what>, or event tomorrow <what> for the whole day";
pub const REMIND: &str = "remind 3pm <what>, remind tomorrow 9am <what>, or remind 20m <what>";
pub const DONE: [&str; 5] = ["today", "yesterday", "week", "last week", "month"];
pub const TIMER: &str = "timer <minutes>, up to 1440, or timer off";
pub const EXPORT: &str = "export text, export word or export csv";
pub const PANEL: &str = "panel on, off, left, right, front or back";
pub const SHORTCUT: &str = "shortcut ctrl+alt+t = <command>, or shortcut del ctrl+alt+t";
pub const BOXES: [&str; 4] = ["tasks", "notes", "clock", "answers"];

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Help,
    Notes,
    Tasks,
    Options,
    Version,
    Undo,
    Sync,
    Update,
    Quit,
    Note(String),
    NoteDelete(usize),
    Task(String),
    Transparency(u8),
    Size(u16),
    Box {
        name: String,
        what: String,
    },
    Say(String),
    Sum(Option<String>),
    Usage(&'static str),
    /// A launcher command that needs a phone.
    PhoneOnly(String),
    Timer(f64),
    TimerOff,
    Remind(String),
    Reminders,
    /// What was ticked, for one of DONE.
    Done(&'static str),
    /// How often a repeating task was done in a row. Empty for all of them.
    Streak(String),
    /// Marks a task as done on an earlier day. Empty to choose what.
    Did(String),
    /// The weekly review.
    Week,
    /// What is due today, or tomorrow.
    Agenda {
        tomorrow: bool,
    },
    Event(String),
    Routines,
    NewRoutine(String, Vec<String>),
    ShowRoutine(String),
    DeleteRoutine(String),
    /// Never read from what was typed: a routine's own word is turned into this later.
    RunRoutine(String),
    Background(String),
    Brightness(u8),
    Open(String),
    Web(String),
    Alias(String, String),
    Unalias(String),
    Export(String),
    /// Empty to turn it on or off.
    Panel(String),
    Shortcuts,
    NewShortcut(String, String),
    DeleteShortcut(String),
    /// Saves the text that is selected in another program.
    Save,
    /// Not a command, so it is something to look for.
    Find(String),
}

pub fn parse(raw: &str) -> Cmd {
    let q = raw.trim();
    let (first, rest) = q.split_once(char::is_whitespace).unwrap_or((q, ""));
    let (word, rest) = (first.to_lowercase(), rest.trim());
    let alone = rest.is_empty();
    match (word.as_str(), alone) {
        ("help" | "?", true) => return Cmd::Help,
        ("notes", true) => return Cmd::Notes,
        ("tasks", true) => return Cmd::Tasks,
        ("options", true) => return Cmd::Options,
        ("version", true) => return Cmd::Version,
        ("undo", true) => return Cmd::Undo,
        ("sync", true) => return Cmd::Sync,
        ("update", true) => return Cmd::Update,
        ("quit", true) => return Cmd::Quit,
        ("note", true) => return Cmd::Usage("note <text>, or notes to see them"),
        ("task", true) => return Cmd::Usage("task <text>, or tasks to see them"),
        ("weight", true) => return Cmd::Usage(PLATE),
        ("tap", true) => return Cmd::Usage(TAP),
        ("bolt", true) => return Cmd::Usage(BOLT),
        ("streak" | "streaks", _) => return Cmd::Streak(rest.into()),
        ("did", _) => return Cmd::Did(rest.into()),
        ("week", true) => return Cmd::Week,
        ("transparency", true) => return Cmd::Usage(TRANSPARENCY),
        ("brightness", true) => return Cmd::Usage(BRIGHTNESS),
        ("size", true) => return Cmd::Usage(SIZE),
        ("box" | "boxes", true) => return Cmd::Usage(BOX),
        ("timer", true) => return Cmd::Usage(TIMER),
        ("remind", true) => return Cmd::Usage(REMIND),
        ("reminders", true) => return Cmd::Reminders,
        ("done", true) => return Cmd::Done("today"),
        ("today", true) => return Cmd::Agenda { tomorrow: false },
        ("tomorrow", true) => return Cmd::Agenda { tomorrow: true },
        ("event", true) => return Cmd::Usage(EVENT),
        ("routine", true) => return Cmd::Usage(ROUTINE),
        ("routines", true) => return Cmd::Routines,
        ("background", true) => return Cmd::Options,
        ("open", true) => return Cmd::Usage("open <program, folder or site>"),
        ("web", true) => return Cmd::Usage("web <search>"),
        ("alias", true) => return Cmd::Usage(ALIAS),
        ("export", true) => return Cmd::Usage(EXPORT),
        ("panel", true) => return Cmd::Panel(String::new()),
        ("shortcuts", true) => return Cmd::Shortcuts,
        ("shortcut", true) => return Cmd::Usage(SHORTCUT),
        ("timer", false) if rest.eq_ignore_ascii_case("off") => return Cmd::TimerOff,
        ("timer", false) => {
            let n = rest.parse().ok().filter(|n: &f64| *n > 0.0 && *n <= 1440.0);
            return n.map_or(Cmd::Usage(TIMER), Cmd::Timer);
        }
        ("remind", false) => return Cmd::Remind(rest.into()),
        ("done", false) => {
            let l = rest.to_lowercase();
            let which = DONE.into_iter().find(|d| *d == l.strip_prefix("this ").unwrap_or(&l));
            return which.map_or(Cmd::Usage("done, then today, yesterday, week, last week, month"), Cmd::Done);
        }
        ("event", false) => return Cmd::Event(rest.into()),
        ("routine", false) => return routine(rest),
        ("background", false) => {
            return match rest.to_lowercase().as_str() {
                m @ ("black" | "green" | "colour" | "image") => Cmd::Background(m.into()),
                "color" => Cmd::Background("colour".into()),
                _ => Cmd::Usage("background black, green, colour or image"),
            }
        }
        ("open", false) => return Cmd::Open(rest.into()),
        ("web", false) => return Cmd::Web(rest.into()),
        ("unalias", false) => return Cmd::Unalias(rest.to_lowercase()),
        ("alias", false) => {
            return match rest.split_once('=').map(|(a, b)| (a.trim(), b.trim())) {
                Some((a, b)) if !a.is_empty() && !b.is_empty() && !a.contains(char::is_whitespace) => Cmd::Alias(a.to_lowercase(), b.into()),
                _ => Cmd::Usage(ALIAS),
            }
        }
        ("export", false) => {
            return match rest.to_lowercase().as_str() {
                k @ ("text" | "word" | "csv") => Cmd::Export(k.into()),
                _ => Cmd::Usage(EXPORT),
            }
        }
        ("panel", false) => {
            return match rest.to_lowercase().as_str() {
                w @ ("on" | "off" | "left" | "right" | "front" | "back") => Cmd::Panel(w.into()),
                _ => Cmd::Usage(PANEL),
            }
        }
        ("shortcut", false) => {
            if let Some(k) = rest.strip_prefix("del ") {
                return keys(k).map_or(Cmd::Usage(SHORTCUT), Cmd::DeleteShortcut);
            }
            return match rest.split_once('=').map(|(k, c)| (keys(k), c.trim())) {
                Some((Some(k), c)) if !c.is_empty() => Cmd::NewShortcut(k, c.into()),
                _ => Cmd::Usage(SHORTCUT),
            };
        }
        ("save", true) => return Cmd::Save,
        ("note", false) => {
            // "note del 2" deletes the second one, but "note del the old ones" is a note.
            return match rest.strip_prefix("del ").and_then(|n| n.trim().parse().ok()) {
                Some(n) => Cmd::NoteDelete(n),
                None => Cmd::Note(rest.into()),
            };
        }
        ("task", false) => return Cmd::Task(rest.into()),
        ("weight", false) => {
            let answer = units::plate(rest).or_else(|| steel::weigh(rest));
            return answer.map_or(Cmd::Usage(PLATE), Cmd::Say);
        }
        ("tap", false) => return steel::tap(rest).map_or(Cmd::Usage(TAP), Cmd::Say),
        ("bolt", false) => return steel::bolt(rest).map_or(Cmd::Usage(BOLT), Cmd::Say),
        ("transparency", false) => {
            return percent(rest)
                .filter(|n| *n <= 100)
                .map_or(Cmd::Usage(TRANSPARENCY), |n| Cmd::Transparency(n as u8))
        }
        ("brightness", false) => return percent(rest).filter(|n| *n <= 100).map_or(Cmd::Usage(BRIGHTNESS), |n| Cmd::Brightness(n as u8)),
        ("size", false) => return percent(rest).filter(|n| (70..=200).contains(n)).map_or(Cmd::Usage(SIZE), Cmd::Size),
        ("box", false) => {
            let l = rest.to_lowercase();
            let w: Vec<&str> = l.split_whitespace().collect();
            return match w[..] {
                [name, what] if BOXES.contains(&name) && ["on", "off", "left", "right", "up", "down"].contains(&what) => Cmd::Box {
                    name: name.into(),
                    what: what.into(),
                },
                _ => Cmd::Usage(BOX),
            };
        }
        ("torch" | "desk" | "widgets" | "apps" | "icons" | "unhide" | "clear" | "setup" | "play" | "pause" | "next" | "prev", true) => {
            return Cmd::PhoneOnly(word)
        }
        ("call" | "text" | "nav" | "alarm" | "wifi" | "bluetooth" | "data" | "kill" | "button" | "front" | "tile" | "fav" | "unfav" | "hide" | "move", _) => {
            return Cmd::PhoneOnly(word)
        }
        ("find", false) => return Cmd::Find(rest.into()),
        _ => {}
    }
    if let Some(a) = units::convert(q).or_else(|| steel::weigh(q)) {
        return Cmd::Say(a);
    }
    if calc::looks_like_sum(q) {
        return Cmd::Sum(calc::eval(q));
    }
    Cmd::Find(q.into())
}

const ALIAS: &str = "alias <word> = <program, folder or site>";

fn routine(rest: &str) -> Cmd {
    if let Some((name, all)) = rest.split_once('=') {
        let name = name.trim().to_lowercase();
        let steps: Vec<String> = all
            .split(if all.contains(';') { ';' } else { ',' })
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if name.is_empty() || name.contains(char::is_whitespace) || name == "del" || steps.is_empty() {
            return Cmd::Usage(ROUTINE);
        }
        return Cmd::NewRoutine(name, steps);
    }
    let l = rest.to_lowercase();
    match l.strip_prefix("del ") {
        Some(w) => Cmd::DeleteRoutine(w.trim().into()),
        None if l.contains(char::is_whitespace) => Cmd::Usage(ROUTINE),
        None => Cmd::ShowRoutine(l),
    }
}

/// A shortcut in one fixed form, such as "ctrl+alt+t". It needs ctrl, alt or super, or to be a function key,
/// so that it can never get in the way of typing.
pub fn keys(s: &str) -> Option<String> {
    let l = s.to_lowercase();
    let mut held = [false; 4];
    let mut key = None;
    for p in l.split('+').map(str::trim) {
        match p {
            "ctrl" | "control" => held[0] = true,
            "alt" => held[1] = true,
            "shift" => held[2] = true,
            "super" | "win" | "meta" => held[3] = true,
            _ if key.is_none() => key = Some(p),
            _ => return None,
        }
    }
    let key = key?;
    let function = key.strip_prefix('f').and_then(|n| n.parse().ok()).is_some_and(|n: u8| (1..=24).contains(&n));
    let named = ["space", "enter", "up", "down", "left", "right", "home", "end", "insert", "pageup", "pagedown"];
    let plain = key.len() == 1 && key.bytes().all(|b| b.is_ascii_alphanumeric());
    if !(function || (plain || named.contains(&key)) && (held[0] || held[1] || held[3])) {
        return None;
    }
    let mut out: Vec<&str> = ["ctrl", "alt", "shift", "super"].into_iter().zip(held).filter(|h| h.1).map(|h| h.0).collect();
    out.push(key);
    Some(out.join("+"))
}

fn percent(s: &str) -> Option<u16> {
    s.strip_suffix('%').unwrap_or(s).trim().parse().ok()
}

/// What to show under the prompt while typing, before enter. Only for answers that change nothing.
pub fn preview(raw: &str) -> Option<String> {
    match parse(raw) {
        Cmd::Say(s) => Some(s),
        // A number alone is not yet a sum.
        Cmd::Sum(Some(s)) if raw.trim().parse::<f64>().is_err() => Some(format!("= {s}")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        assert_eq!(parse(" note check welds "), Cmd::Note("check welds".into()));
        assert_eq!(parse("note del 2"), Cmd::NoteDelete(2));
        assert_eq!(parse("note del the old ones"), Cmd::Note("del the old ones".into()));
        assert_eq!(parse("Task order plate"), Cmd::Task("order plate".into()));
        assert_eq!(parse("2400/3"), Cmd::Sum(Some("800".into())));
        assert_eq!(parse("2+"), Cmd::Sum(None));
        assert_eq!(parse("25.4mm in"), Cmd::Say("1 in".into()));
        let beam = Cmd::Say("242.4 kg (310UB40.4, 40.4 kg/m)".into());
        assert_eq!(parse("310ub40.4 6m"), beam);
        assert_eq!(parse("Weight 310UB40.4 6m"), beam);
        assert_eq!(parse("weight 310ub40.4 cheese"), Cmd::Usage(PLATE));
        assert_eq!(parse("Tap M12"), Cmd::Say("M12 x 1.75: 10.2 mm drill".into()));
        for bad in ["tap", "tap m13", "Tap water"] {
            assert_eq!(parse(bad), Cmd::Usage(TAP), "{bad}");
        }
        assert_eq!(parse("bolt"), Cmd::Usage(BOLT));
        assert_eq!(parse("bolt m11"), Cmd::Usage(BOLT));
        assert_eq!(parse("2400x1200x6"), Cmd::Find("2400x1200x6".into()));
        assert_eq!(parse("streak"), Cmd::Streak("".into()));
        assert_eq!(parse("streaks gym"), Cmd::Streak("gym".into()));
        assert_eq!(parse("Streak Gym"), Cmd::Streak("Gym".into()));
        assert_eq!(parse("did"), Cmd::Did("".into()));
        assert_eq!(parse("Did gym fri"), Cmd::Did("gym fri".into()));
        assert_eq!(parse("week"), Cmd::Week);
        assert_eq!(parse("week off"), Cmd::Find("week off".into()));
        assert_eq!(parse("transparency 60%"), Cmd::Transparency(60));
        assert_eq!(parse("transparency 101"), Cmd::Usage(TRANSPARENCY));
        assert_eq!(parse("Brightness 60%"), Cmd::Brightness(60));
        assert_eq!(parse("brightness 101"), Cmd::Usage(BRIGHTNESS));
        assert_eq!(parse("brightness 0"), Cmd::Brightness(0));
        assert_eq!(parse("size 125"), Cmd::Size(125));
        assert_eq!(parse("size 20"), Cmd::Usage(SIZE));
        assert_eq!(
            parse("box Clock OFF"),
            Cmd::Box {
                name: "clock".into(),
                what: "off".into()
            }
        );
        assert_eq!(parse("box clock sideways"), Cmd::Usage(BOX));
        assert_eq!(parse("torch"), Cmd::PhoneOnly("torch".into()));
        assert_eq!(parse("timer 10"), Cmd::Timer(10.0));
        assert_eq!(parse("timer off"), Cmd::TimerOff);
        for bad in ["timer 0", "timer 1441", "timer x", "timer NaN", "timer inf"] {
            assert_eq!(parse(bad), Cmd::Usage(TIMER), "{bad}");
        }
        assert_eq!(parse("alias Mail = outlook new"), Cmd::Alias("mail".into(), "outlook new".into()));
        for (s, want) in [("done", "today"), ("Done this week", "week"), ("done last week", "last week")] {
            assert_eq!(parse(s), Cmd::Done(want));
        }
        assert_eq!(parse("done oven"), Cmd::Usage("done, then today, yesterday, week, last week, month"));
        assert_eq!(parse("today bolts"), Cmd::Find("today bolts".into()));
        assert_eq!(parse("background Color"), Cmd::Background("colour".into()));
        assert_eq!(parse("order plate"), Cmd::Find("order plate".into()));
        assert_eq!(parse("play store"), Cmd::Find("play store".into()));
        assert_eq!(parse(""), Cmd::Find("".into()));
    }

    #[test]
    fn routines() {
        let l = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse("routine Work = sync, open outlook,, today"),
            Cmd::NewRoutine("work".into(), l(&["sync", "open outlook", "today"]))
        );
        assert_eq!(
            parse("routine shop=note milk, eggs; maps"),
            Cmd::NewRoutine("shop".into(), l(&["note milk, eggs", "maps"]))
        );
        assert_eq!(parse("routine del work"), Cmd::DeleteRoutine("work".into()));
        assert_eq!(parse("routine work"), Cmd::ShowRoutine("work".into()));
        for bad in [
            "routine",
            "routine = today",
            "routine two words = today",
            "routine work =",
            "routine two words",
            "routine del = today",
        ] {
            assert_eq!(parse(bad), Cmd::Usage(ROUTINE), "{bad}");
        }
    }

    #[test]
    fn shortcuts() {
        for (s, want) in [
            ("Alt + Ctrl+T", "ctrl+alt+t"),
            ("f9", "f9"),
            ("win+1", "super+1"),
            ("ctrl+shift+up", "ctrl+shift+up"),
        ] {
            assert_eq!(keys(s).as_deref(), Some(want), "{s}");
        }
        for bad in ["t", "shift+t", "ctrl", "ctrl+t+y", "", "f25", "ctrl+é", "enter", "ctrl++"] {
            assert_eq!(keys(bad), None, "{bad}");
        }
        assert_eq!(
            parse("shortcut Ctrl+Alt+T = timer 10"),
            Cmd::NewShortcut("ctrl+alt+t".into(), "timer 10".into())
        );
        assert_eq!(parse("shortcut t = timer 10"), Cmd::Usage(SHORTCUT));
        assert_eq!(parse("shortcut del alt+ctrl+t"), Cmd::DeleteShortcut("ctrl+alt+t".into()));
    }

    #[test]
    fn answers_while_typing() {
        assert_eq!(preview("weight 2400x1200x6").as_deref(), Some("135.65 kg (steel, 7850 kg/m3)"));
        assert_eq!(preview("12*(3+4)").as_deref(), Some("= 84"));
        for q in ["12", "12*", "note 1+1", "weight", "plate"] {
            assert_eq!(preview(q), None, "{q}");
        }
    }
}
