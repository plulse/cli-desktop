//! Reads what was typed. The words and their answers are the launcher's.
use crate::{calc, units};

pub const PLATE: &str = "weight 2400x1200x6, then steel, stainless or alu, and a quantity if you like";
pub const TRANSPARENCY: &str = "transparency 0 to 100";
pub const SIZE: &str = "size 70 to 200, where 100 is normal";
pub const BOX: &str = "box <name> on, off, left, right, up or down";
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
    /// A launcher command that this app will have, but doesn't yet.
    Later(String),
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
        ("quit", true) => return Cmd::Quit,
        ("note", true) => return Cmd::Usage("note <text>, or notes to see them"),
        ("task", true) => return Cmd::Usage("task <text>, or tasks to see them"),
        ("weight", true) => return Cmd::Usage(PLATE),
        ("transparency", true) => return Cmd::Usage(TRANSPARENCY),
        ("size", true) => return Cmd::Usage(SIZE),
        ("box" | "boxes", true) => return Cmd::Usage(BOX),
        ("note", false) => {
            // "note del 2" deletes the second one, but "note del the old ones" is a note.
            return match rest.strip_prefix("del ").and_then(|n| n.trim().parse().ok()) {
                Some(n) => Cmd::NoteDelete(n),
                None => Cmd::Note(rest.into()),
            };
        }
        ("task", false) => return Cmd::Task(rest.into()),
        ("weight", false) => return units::plate(rest).map_or(Cmd::Usage(PLATE), Cmd::Say),
        ("transparency", false) => {
            return percent(rest)
                .filter(|n| *n <= 100)
                .map_or(Cmd::Usage(TRANSPARENCY), |n| Cmd::Transparency(n as u8))
        }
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
        ("timer" | "event" | "routine" | "background" | "remind" | "alias" | "unalias", _) => return Cmd::Later(word),
        ("routines" | "reminders" | "today" | "tomorrow", true) => return Cmd::Later(word),
        ("open" | "web", false) => return Cmd::Later(word),
        ("find", false) => return Cmd::Find(rest.into()),
        _ => {}
    }
    if let Some(a) = units::convert(q) {
        return Cmd::Say(a);
    }
    if calc::looks_like_sum(q) {
        return Cmd::Sum(calc::eval(q));
    }
    Cmd::Find(q.into())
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

/// Whether every word of the search is somewhere in the text.
pub fn found(text: &str, query: &str) -> bool {
    let t = text.to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| t.contains(w))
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
        assert_eq!(parse("transparency 60%"), Cmd::Transparency(60));
        assert_eq!(parse("transparency 101"), Cmd::Usage(TRANSPARENCY));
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
        assert_eq!(parse("timer 10"), Cmd::Later("timer".into()));
        assert_eq!(parse("order plate"), Cmd::Find("order plate".into()));
        assert_eq!(parse("play store"), Cmd::Find("play store".into()));
        assert_eq!(parse(""), Cmd::Find("".into()));
    }

    #[test]
    fn answers_while_typing() {
        assert_eq!(preview("weight 2400x1200x6").as_deref(), Some("135.65 kg (steel, 7850 kg/m3)"));
        assert_eq!(preview("12*(3+4)").as_deref(), Some("= 84"));
        for q in ["12", "12*", "note 1+1", "weight", "plate"] {
            assert_eq!(preview(q), None, "{q}");
        }
    }

    #[test]
    fn search() {
        assert!(found("Order plate #work", "PLATE wor"));
        assert!(!found("Order plate #work", "plate home"));
        assert!(found("anything", " "));
    }
}
