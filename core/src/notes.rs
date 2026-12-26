//! Notes and tasks, and how two copies of them are joined. notes-format/README.md has the rules.
use regex::Regex;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Deletions are remembered for this long, in milliseconds.
pub const YEAR: i64 = 366 * 24 * 60 * 60 * 1000;
const KNOWN: [&str; 7] = ["id", "kind", "text", "done", "made", "changed", "deleted"];
static OURS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^\s*\{\s*"app"\s*:\s*"cli-notes""#).unwrap());

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub note: bool,
    pub text: String,
    pub done: bool,
    pub made: i64,
    pub changed: i64,
    pub gone: bool,
    /// Whatever else the file says about it, in order of name. It is kept and handed back untouched.
    pub extra: Vec<(String, Value)>,
}

impl Item {
    fn detail(&self, name: &str) -> Option<&Value> {
        self.extra.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }
    pub fn pinned(&self) -> bool {
        self.detail("pinned") == Some(&Value::Bool(true))
    }
    /// Where it is shown. Without one it goes by when it was made.
    pub fn place(&self) -> i64 {
        self.detail("place").and_then(Value::as_i64).unwrap_or(self.made)
    }
    /// The other details as the launcher writes them, which decides a tie.
    pub fn repeats(&self) -> bool {
        !self.note && self.detail("repeat").is_some()
    }

    fn extra_text(&self) -> String {
        if self.extra.is_empty() {
            return String::new();
        }
        let mut s = String::from("{");
        for (i, (k, v)) in self.extra.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            quote(k, &mut s);
            s.push(':');
            json(v, &mut s);
        }
        s.push('}');
        s
    }
}

/// Text is compared by UTF-16 unit, as Kotlin does. Rust compares UTF-8, which puts emoji elsewhere.
fn utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Later change wins. A tie has to come out the same on every device.
fn newer(a: &Item, b: &Item) -> Ordering {
    (a.changed, a.gone, a.done)
        .cmp(&(b.changed, b.gone, b.done))
        .then_with(|| utf16(&a.text, &b.text))
        .then_with(|| utf16(&a.extra_text(), &b.extra_text()))
}

pub fn merge(a: &[Item], b: &[Item], now: i64) -> Vec<Item> {
    let mut best: HashMap<&str, &Item> = HashMap::new();
    for i in a.iter().chain(b) {
        let e = best.entry(&i.id).or_insert(i);
        if newer(i, e) == Ordering::Greater {
            *e = i;
        }
    }
    let mut all: Vec<Item> = best.into_values().filter(|i| !i.gone || i.changed > now - YEAR).cloned().collect();
    all.sort_by(|a, b| a.made.cmp(&b.made).then_with(|| utf16(&a.id, &b.id)));
    all
}

/// Whether both hold the same items, in any order.
pub fn same(a: &[Item], b: &[Item]) -> bool {
    let by: HashMap<&str, &Item> = b.iter().map(|i| (i.id.as_str(), i)).collect();
    a.len() == b.len() && by.len() == b.len() && a.iter().all(|i| by.get(i.id.as_str()) == Some(&i))
}

/// What is shown: pinned first, then by place.
pub fn live(l: &[Item], note: bool) -> Vec<&Item> {
    let mut v: Vec<&Item> = l.iter().filter(|i| i.note == note && !i.gone).collect();
    v.sort_by(|a, b| b.pinned().cmp(&a.pinned()).then(a.place().cmp(&b.place())).then_with(|| utf16(&a.id, &b.id)));
    v
}

fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' | '/' => {
                out.push('\\');
                out.push(c)
            }
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{c}' => out.push_str("\\f"),
            c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json(v: &Value, out: &mut String) {
    match v {
        Value::String(s) => quote(s, out),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json(x, out);
            }
            out.push(']');
        }
        Value::Object(o) => {
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                quote(k, out);
                out.push(':');
                json(x, out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

pub fn write(l: &[Item]) -> String {
    let mut s = String::from(r#"{"app":"cli-notes","version":1,"items":["#);
    for (n, i) in l.iter().enumerate() {
        if n > 0 {
            s.push(',');
        }
        s.push_str("{\"id\":");
        quote(&i.id, &mut s);
        s.push_str(if i.note {
            ",\"kind\":\"note\",\"text\":"
        } else {
            ",\"kind\":\"task\",\"text\":"
        });
        quote(&i.text, &mut s);
        s.push_str(&format!(
            ",\"done\":{},\"made\":{},\"changed\":{},\"deleted\":{}",
            i.done, i.made, i.changed, i.gone
        ));
        for (k, v) in &i.extra {
            s.push(',');
            quote(k, &mut s);
            s.push(':');
            json(v, &mut s);
        }
        s.push('}');
    }
    s.push_str("]}");
    s
}

#[derive(Debug, PartialEq)]
pub enum Read {
    Items(Vec<Item>),
    /// Nothing in it, or part of one of ours. Every device holds a full copy to fill it from again.
    Broken,
}

/// The reason is for the user, and means the file must be left alone.
pub fn parse(s: &str) -> Result<Read, String> {
    if s.trim().is_empty() {
        return Ok(Read::Broken);
    }
    if !OURS.is_match(s) {
        return Err("that file is not a notes file".into());
    }
    let Ok(o) = serde_json::from_str::<Value>(s) else {
        return Ok(Read::Broken);
    };
    if o["version"].as_i64() != Some(1) {
        return Err("that file is from a newer version".into());
    }
    let Some(a) = o["items"].as_array() else {
        return Ok(Read::Broken);
    };
    // One bad item stops everything: leaving it out would delete it from the file on the next save.
    a.iter()
        .map(item)
        .collect::<Option<Vec<_>>>()
        .map(Read::Items)
        .ok_or_else(|| "something in that file can't be read".into())
}

fn item(v: &Value) -> Option<Item> {
    let o = v.as_object()?;
    let mut extra: Vec<(String, Value)> = o
        .iter()
        .filter(|(k, _)| !KNOWN.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    extra.sort_by(|a, b| utf16(&a.0, &b.0));
    Some(Item {
        id: o.get("id")?.as_str()?.into(),
        note: match o.get("kind")?.as_str()? {
            "note" => true,
            "task" => false,
            _ => return None,
        },
        text: o.get("text")?.as_str()?.into(),
        done: o.get("done")?.as_bool()?,
        made: o.get("made")?.as_i64()?,
        changed: o.get("changed")?.as_i64()?,
        gone: o.get("deleted")?.as_bool()?,
        extra,
    })
}

/// One thing that can be undone: the items as they were, and when each was changed by it.
#[derive(Debug, Clone)]
struct Step {
    what: String,
    was: Vec<(Option<Item>, String, i64)>,
}

/// This device's full copy. Every change gives back whether anything was changed.
#[derive(Default)]
pub struct Book {
    pub items: Vec<Item>,
    steps: Vec<Step>,
}

impl Book {
    pub fn new(items: Vec<Item>) -> Self {
        Book { items, steps: vec![] }
    }

    pub fn add(&mut self, note: bool, text: &str, now: i64) -> bool {
        let text = tidy(note, text);
        if text.is_empty() {
            return false;
        }
        // Later than every other, so that it goes last even if a clock was wrong once.
        let made = self.items.iter().map(|i| i.made.max(i.place()) + 1).max().unwrap_or(0).max(now);
        let id = uuid::Uuid::new_v4().to_string();
        self.items.push(Item {
            id: id.clone(),
            note,
            text,
            done: false,
            made,
            changed: now,
            gone: false,
            extra: vec![],
        });
        self.remember(if note { "added note" } else { "added task" }, vec![(None, id, now)]);
        true
    }

    pub fn edit(&mut self, id: &str, text: &str, now: i64) -> bool {
        let Some(i) = self.get(id) else { return false };
        let text = tidy(i.note, text);
        if text.is_empty() || text == i.text {
            return false;
        }
        let what = if i.note { "changed note" } else { "changed task" };
        self.change(what, &[id], now, |i| i.text = text.clone())
    }

    /// Ticking a repeating task has to move it to its next time. Marking it as done would stop it repeating,
    /// so it is left alone until this program can work out the next time.
    pub fn tick(&mut self, id: &str, now: i64) -> bool {
        let Some(i) = self.get(id).filter(|i| !i.note) else {
            return false;
        };
        if !i.done && i.repeats() {
            return false;
        }
        let what = if i.done { "unticked task" } else { "ticked task" };
        self.change(what, &[id], now, |i| i.done = !i.done)
    }

    /// The words and details go too: only the fact that it was deleted is kept.
    pub fn delete(&mut self, id: &str, now: i64) -> bool {
        let Some(i) = self.get(id) else { return false };
        let what = if i.note { "deleted note" } else { "deleted task" };
        self.change(what, &[id], now, wipe)
    }

    pub fn clear_ticked(&mut self, now: i64) -> bool {
        let ids: Vec<String> = live(&self.items, false).iter().filter(|i| i.done).map(|i| i.id.clone()).collect();
        self.change("cleared ticked tasks", &ids.iter().map(String::as_str).collect::<Vec<_>>(), now, wipe)
    }

    pub fn can_undo(&self) -> Option<&str> {
        self.steps.last().map(|s| s.what.as_str())
    }

    /// Puts back the last change, and says what it was. Anything another device has changed since is left as it is.
    pub fn undo(&mut self, now: i64) -> Option<(String, bool)> {
        let step = self.steps.pop()?;
        let mut all = true;
        for (was, id, changed) in step.was {
            let Some(i) = self.items.iter_mut().find(|i| i.id == id && i.changed == changed) else {
                all = false;
                continue;
            };
            let at = now.max(i.changed + 1);
            match was {
                Some(w) => {
                    // The step before this one now leads to here, so it can be undone next.
                    for e in self.steps.iter_mut().flat_map(|s| &mut s.was).filter(|e| e.1 == id && e.2 == w.changed) {
                        e.2 = at;
                    }
                    *i = w;
                }
                None => wipe(i),
            }
            i.changed = at;
        }
        Some((step.what, all))
    }

    /// Joins what another copy holds. Gives back whether that changed this one.
    pub fn join(&mut self, theirs: &[Item], now: i64) -> bool {
        let all = merge(&self.items, theirs, now);
        let changed = !same(&all, &self.items);
        if changed {
            self.items = all;
        }
        changed
    }

    fn get(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id && !i.gone)
    }

    fn change(&mut self, what: &str, ids: &[&str], now: i64, f: impl Fn(&mut Item)) -> bool {
        let ids: HashSet<&str> = ids.iter().copied().collect();
        let mut was = vec![];
        for i in self.items.iter_mut().filter(|i| ids.contains(i.id.as_str())) {
            let old = i.clone();
            f(i);
            i.changed = now.max(old.changed + 1);
            was.push((Some(old), i.id.clone(), i.changed));
        }
        let any = !was.is_empty();
        if any {
            self.remember(what, was);
        }
        any
    }

    fn remember(&mut self, what: &str, was: Vec<(Option<Item>, String, i64)>) {
        self.steps.push(Step { what: what.into(), was });
        if self.steps.len() > 100 {
            self.steps.remove(0);
        }
    }
}

fn wipe(i: &mut Item) {
    i.text.clear();
    i.done = false;
    i.gone = true;
    i.extra.clear();
}

/// A task is one line. A note keeps its line breaks.
fn tidy(note: bool, s: &str) -> String {
    if note {
        s.replace("\r\n", "\n").trim().into()
    } else {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}
