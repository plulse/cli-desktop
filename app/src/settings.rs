//! What this computer remembers besides notes. None of it goes in the shared file.
use cli_core::cmd::BOXES;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub file: Option<PathBuf>,
    /// Text size, in percent.
    pub size: u16,
    /// How see-through the windows are, in percent.
    pub transparency: u8,
    /// The boxes in the left and right columns, from the top. One in neither is off.
    pub columns: [Vec<String>; 2],
    /// black, green or colour. The last two show the user's picture, in shades of green or as it is.
    pub background: String,
    /// When the picture was chosen, or 0 without one.
    pub picture: i64,
    /// Of the picture, 10 to 100.
    pub brightness: u8,
    pub panel: Panel,
    pub routines: BTreeMap<String, Vec<String>>,
    pub aliases: BTreeMap<String, String>,
    pub shortcuts: BTreeMap<String, String>,
    /// Whether this computer says when a task with a time comes due.
    pub due_alerts: bool,
    /// Tasks due before this never do.
    pub due_seen: i64,
    /// Those that have been said, as "id|when".
    pub due_rung: BTreeSet<String>,
    /// When the timer ends, or 0.
    pub timer: i64,
    pub timer_rang: bool,
}

/// The tasks at the edge of the screen.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Panel {
    pub on: bool,
    pub left: bool,
    /// Under other windows instead of over them.
    pub back: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let l = |s: &[&str]| s.iter().map(|b| b.to_string()).collect();
        Settings {
            file: None,
            size: 100,
            transparency: 0,
            columns: [l(&["tasks"]), l(&["clock", "notes", "answers"])],
            background: "black".into(),
            picture: 0,
            brightness: 40,
            panel: Panel::default(),
            routines: BTreeMap::new(),
            aliases: BTreeMap::new(),
            shortcuts: BTreeMap::new(),
            due_alerts: true,
            due_seen: 0,
            due_rung: BTreeSet::new(),
            timer: 0,
            timer_rang: false,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        let mut s = match fs::read_to_string(path).map(|t| serde_json::from_str(&t)) {
            Ok(Ok(s)) => s,
            Ok(Err(_)) => {
                // Routines and shortcuts are worth keeping, even in a file that has to be put right by hand.
                let _ = fs::copy(path, path.with_extension("damaged"));
                Settings::default()
            }
            Err(_) => Settings::default(),
        };
        if !["black", "green", "colour"].contains(&s.background.as_str()) || s.picture == 0 {
            s.background = "black".into();
        }
        s.size = s.size.clamp(70, 200);
        s.transparency = s.transparency.min(100);
        s.brightness = s.brightness.clamp(10, 100);
        let mut seen = vec![];
        for c in &mut s.columns {
            c.retain(|b| {
                let new = BOXES.contains(&b.as_str()) && !seen.contains(b);
                seen.push(b.clone());
                new
            });
        }
        s
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let new = path.with_extension("new");
        fs::write(&new, serde_json::to_string_pretty(self)?)?;
        fs::rename(new, path)
    }

    /// Turns a box on or off, or moves it. Gives back what to say.
    pub fn arrange(&mut self, name: &str, what: &str) -> String {
        let at = (0..2).find_map(|c| self.columns[c].iter().position(|b| b == name).map(|i| (c, i)));
        match (what, at) {
            ("on", Some(_)) => return format!("{name} is on already"),
            ("on", None) => self.columns[if name == "tasks" { 0 } else { 1 }].push(name.into()),
            (_, None) => return format!("{name} is off. Type box {name} on"),
            ("off", Some((c, i))) => {
                self.columns[c].remove(i);
            }
            ("left" | "right", Some((c, i))) => {
                let to = usize::from(what == "right");
                if to != c {
                    let b = self.columns[c].remove(i);
                    let row = i.min(self.columns[to].len());
                    self.columns[to].insert(row, b);
                }
            }
            ("up", Some((c, i))) if i > 0 => self.columns[c].swap(i, i - 1),
            ("down", Some((c, i))) if i + 1 < self.columns[c].len() => self.columns[c].swap(i, i + 1),
            _ => {}
        }
        format!("{name} {what}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes() {
        let mut s = Settings::default();
        s.arrange("clock", "off");
        s.arrange("answers", "up");
        assert_eq!(s.columns, [vec!["tasks"], vec!["answers", "notes"]]);
        s.arrange("notes", "left");
        s.arrange("clock", "on");
        assert_eq!(s.columns, [vec!["tasks", "notes"], vec!["answers", "clock"]]);
        for w in ["up", "left"] {
            s.arrange("tasks", w);
        }
        assert_eq!(s.columns[0], ["tasks", "notes"]);
        s.arrange("clock", "off");
        assert!(s.arrange("clock", "up").contains("is off"));
    }

    #[test]
    fn a_damaged_file_is_not_the_end() {
        let dir = std::env::temp_dir().join(format!("cli-desktop-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        assert_eq!(Settings::load(&p), Settings::default());
        fs::write(
            &p,
            "{\"size\":5000,\"transparency\":200,\"brightness\":0,\"columns\":[[\"notes\",\"notes\",\"cheese\"],[\"notes\"]]}",
        )
        .unwrap();
        let s = Settings::load(&p);
        assert_eq!(
            (s.size, s.transparency, s.brightness, s.columns.clone()),
            (200, 100, 10, [vec!["notes".to_string()], vec![]])
        );
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
        fs::write(&p, "{\"size\":").unwrap();
        assert_eq!(Settings::load(&p), Settings::default());
        assert_eq!(fs::read_to_string(p.with_extension("damaged")).unwrap(), "{\"size\":");
        fs::remove_dir_all(dir).unwrap();
    }
}
