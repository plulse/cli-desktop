//! Notes and tasks, and how two copies of them are joined. notes-format/README.md has the rules.
use crate::due::{Due, Plan, Repeat, Span};
use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use regex::Regex;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::LazyLock;

/// Deletions are remembered for this long, in milliseconds.
pub const YEAR: i64 = 366 * 24 * 60 * 60 * 1000;
/// How many of the days it was ticked are written down for a task.
pub const MOST: usize = 100;
/// The same with a target, where 100 can be as little as 14 weeks.
pub const MANY: usize = 400;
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
    fn due_in(&self, name: &str) -> Option<Due> {
        Due::read(self.detail(name)?.as_str()?)
    }
    pub fn due(&self) -> Option<Due> {
        self.due_in("due").filter(|_| !self.note)
    }
    /// It needs a day to count from.
    pub fn repeat(&self) -> Option<Repeat> {
        let due = self.due()?;
        let r = Repeat::read(self.detail("repeat")?.as_str()?)?;
        Some(self.target(r, self.slot().unwrap_or(due)).unwrap_or(r))
    }
    /// An app that doesn't know targets leaves one behind when it changes how a task repeats. That one doesn't count.
    fn target(&self, r: Repeat, end: Due) -> Option<Repeat> {
        let span = match r {
            Repeat::Weeks(1) => Span::Week,
            Repeat::Months(1, 31) => Span::Month,
            _ => return None,
        };
        let times = self.detail("target")?.as_u64()?.try_into().ok()?;
        Repeat::target(times, span).filter(|_| end == Due::day(span.end(end.at.date())))
    }
    /// When a repeating one was meant to be, if just this one was moved.
    pub fn slot(&self) -> Option<Due> {
        self.due_in("slot")
    }
    /// For a repeating one: the day it was last ticked, when it was due then, and its slot if it had one.
    fn last(&self) -> Option<(NaiveDate, Due, Option<Due>)> {
        let l = self.detail("last")?.as_array()?;
        let l = l.iter().map(|d| Due::read(d.as_str()?)).collect::<Option<Vec<_>>>()?;
        match l[..] {
            [day, due] if !day.timed => Some((day.at.date(), due, None)),
            [day, due, slot] if !day.timed => Some((day.at.date(), due, Some(slot))),
            _ => None,
        }
    }
    /// A repeating one that was ticked today stays ticked until tomorrow, unless it has caught up only as far as today.
    pub fn resting(&self, today: NaiveDate) -> bool {
        if let Some(Repeat::Target(..)) = self.repeat() {
            return self.known().contains(&today);
        }
        self.repeat().is_some() && self.last().is_some_and(|l| l.0 == today) && self.due().is_some_and(|d| d.at.date() > today)
    }
    /// With a target it also stays ticked for the rest of the week or month once that is reached.
    pub fn ticked(&self, today: NaiveDate) -> bool {
        self.done || self.resting(today) || self.progress(today).is_some_and(|p| p.done >= p.times)
    }

    /// How far one with a target is in this week or month.
    pub fn progress(&self, today: NaiveDate) -> Option<Progress> {
        let Some(Repeat::Target(times, span)) = self.repeat() else { return None };
        let days: BTreeSet<NaiveDate> = self.known().into_iter().collect();
        let done = days.range(span.first(today).min(today)..=today).count() as u32;
        Some(Progress { done, times, span })
    }
    /// When it is due, as shown today. With a target that is the first day that can't be skipped any more, or in the
    /// next week or month once it is reached or out of reach, unless just this one was moved.
    pub fn when(&self, today: NaiveDate) -> Option<Due> {
        let Some(p) = self.progress(today).filter(|_| self.slot().is_none()) else {
            return self.due();
        };
        let days = |n: u32| TimeDelta::days(n.into());
        let from = today + days(self.resting(today).into());
        let this = (p.done < p.times).then(|| p.span.end(today) - days(p.times.saturating_sub(p.done + 1)));
        let day = this.filter(|d| *d >= from).unwrap_or_else(|| {
            // A month can have fewer days than the target.
            let end = p.span.next_end(today);
            (end - days(p.times - 1)).max(p.span.first(end))
        });
        Some(Due::day(day))
    }
    /// Its words for a short list, with how far it is with a target, or else how often it repeats.
    pub fn short(&self, today: NaiveDate) -> String {
        let more = match (self.progress(today), self.repeat()) {
            (Some(p), _) => format!(" {}/{}", p.done, p.times),
            (None, Some(r)) => format!(", {}", r.words()),
            _ => String::new(),
        };
        format!("{}{more}", self.text)
    }

    /// The days it was ticked, oldest first, as far as they are written down.
    fn finished(&self) -> Vec<NaiveDate> {
        let day = |d: &Value| Due::read(d.as_str()?).filter(|d| !d.timed).map(|d| d.at.date());
        let l = self.detail("finished").and_then(Value::as_array);
        l.and_then(|l| l.iter().map(day).collect()).unwrap_or_default()
    }
    /// The same for a repeating one, with the last if an app that doesn't write them down ticked it.
    fn known(&self) -> Vec<NaiveDate> {
        let mut l = self.finished();
        l.extend(self.last().map(|last| last.0).filter(|d| !l.contains(d)));
        l.sort();
        l
    }
    /// The days that any task was ticked, as far as can be told. `day_of` is the day here at some time.
    pub fn days(&self, day_of: impl Fn(i64) -> NaiveDate) -> Vec<NaiveDate> {
        if self.note {
            return vec![];
        }
        let none = self.done && self.finished().is_empty();
        let mut l = if self.repeat().is_some() { self.known() } else { self.finished() };
        if let Some(d) = none.then(|| day_of(self.changed)).filter(|d| !l.contains(d)) {
            l.push(d);
        }
        l.sort();
        l
    }
    /// Its words, also after it was cleared away as done.
    pub fn words(&self) -> Option<&str> {
        if self.gone {
            self.detail("was")?.as_str()
        } else {
            Some(&self.text)
        }
    }
    /// How many days are kept.
    fn most(&self) -> usize {
        match self.repeat() {
            Some(Repeat::Target(..)) => MANY,
            _ => MOST,
        }
    }
    fn set_finished(&mut self, l: &[NaiveDate], most: usize) {
        let l: Vec<Value> = l[l.len().saturating_sub(most)..].iter().map(|d| d.to_string().into()).collect();
        self.set("finished", (!l.is_empty()).then(|| l.into()));
    }
    fn finish(&mut self, day: NaiveDate) {
        let mut l = self.finished();
        l.push(day);
        self.set_finished(&l, self.most());
    }
    /// Takes back the latest, or only if it was on that day.
    fn unfinish(&mut self, day: Option<NaiveDate>) {
        let mut l = self.finished();
        if l.last().is_some_and(|d| day.is_none_or(|day| *d == day)) {
            l.pop();
            self.set_finished(&l, l.len());
        }
    }
    /// Takes back a day whole, also if it is there twice.
    fn unfinish_all(&mut self, day: NaiveDate) {
        let mut l = self.finished();
        if l.contains(&day) {
            l.retain(|d| *d != day);
            self.set_finished(&l, l.len());
        }
    }

    /// Writes a day down among the others, which stay in order.
    fn enter(&mut self, day: NaiveDate) {
        let mut l = self.finished();
        l.insert(l.iter().rposition(|d| *d <= day).map_or(0, |n| n + 1), day);
        self.set_finished(&l, self.most());
    }
    fn set_last(&mut self, day: NaiveDate, due: Due, slot: Option<Due>) {
        let l: Vec<Value> = [Some(Due::day(day)), Some(due), slot]
            .into_iter()
            .flatten()
            .map(|d| d.to_string().into())
            .collect();
        self.set("last", Some(l.into()));
    }
    /// Ticked for a day before today, which was forgotten then. The rules are in notes-format/README.md, under Marking an
    /// earlier day. `days` are those it was ticked so far.
    fn did(&mut self, day: NaiveDate, days: &[NaiveDate]) {
        let (Some(due), Some(repeat)) = (self.due(), self.repeat()) else {
            if self.done {
                self.unfinish(None);
            }
            self.done = true;
            return self.enter(day);
        };
        let first = |due: Due, slot: Option<Due>| slot.map_or(due.at, |s| s.at.min(due.at)).date();
        let target = matches!(repeat, Repeat::Target(..));
        if days.iter().any(|d| *d > day) {
            // It was ticked since. If that was late for this same time, that tick now counts for the next one, when that had come.
            if let Some((ticked, due, slot)) = self.last().filter(|l| !target && l.0 > day && first(l.1, l.2) <= day) {
                if let Some(next) = repeat.after(due, slot, day) {
                    if next.at.date() <= ticked {
                        if let Some(due) = repeat.after(next, None, ticked) {
                            self.set("due", Some(due.to_string().into()));
                        }
                    }
                    self.set_last(ticked, next, None);
                }
            }
            return self.enter(day);
        }
        let slot = self.slot();
        // Before it is due, it is only early if the time before that was done. Otherwise it was for that one.
        let early = || {
            let on = repeat.around(slot.unwrap_or(due).at.date(), day, day);
            on.first().is_some_and(|from| days.iter().any(|d| d >= from))
        };
        if first(due, slot) <= day || !target && early() {
            if let Some(next) = repeat.after(due, slot, day) {
                self.set("due", Some(next.to_string().into()));
                self.set("slot", None);
                self.set_last(day, due, slot);
            }
        }
        self.enter(day);
    }
    /// Not ticked on that day after all.
    fn undid(&mut self, day: NaiveDate, days: &[NaiveDate]) {
        if self.repeat().is_none() {
            self.done &= days.last() != Some(&day);
        } else {
            // Only an app that doesn't know repeating marks one of those as done.
            self.done &= !self.finished().is_empty();
            if let Some((_, due, slot)) = self.last().filter(|l| l.0 == day) {
                self.set("due", Some(due.to_string().into()));
                self.set("slot", slot.map(|s| s.to_string().into()));
                self.set("last", None);
            }
        }
        self.unfinish_all(day);
    }

    /// Changes one detail, or takes it away. The rest stay, whoever wrote them.
    fn set(&mut self, name: &str, v: Option<Value>) {
        self.extra.retain(|(k, _)| k != name);
        if let Some(v) = v {
            self.extra.push((name.into(), v));
            self.extra.sort_by(|a, b| utf16(&a.0, &b.0));
        }
    }
    fn time(&mut self, due: Option<Due>, repeat: Option<Repeat>, slot: Option<Due>) {
        self.set("due", due.map(|d| d.to_string().into()));
        self.set("repeat", repeat.map(|r| r.to_string().into()));
        let target = if let Some(Repeat::Target(n, _)) = repeat { Some(n.into()) } else { None };
        self.set("target", target);
        self.set("slot", slot.map(|d| d.to_string().into()));
        self.set("last", None);
    }

    /// The other details as the launcher writes them, which decides a tie.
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

/// How many days of a week or month a task was ticked, out of its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub done: u32,
    pub times: u32,
    pub span: Span,
}

impl fmt::Display for Progress {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}/{} this {}", self.done, self.times, self.span)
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

/// What was ticked on each day, from the first to the last. `day_of` is the day here at some time.
pub fn done(l: &[Item], from: NaiveDate, to: NaiveDate, day_of: impl Fn(i64) -> NaiveDate) -> BTreeMap<NaiveDate, Vec<&str>> {
    let mut all: BTreeMap<NaiveDate, Vec<&str>> = BTreeMap::new();
    for i in l {
        let Some(words) = i.words() else { continue };
        for d in i.days(&day_of).into_iter().collect::<BTreeSet<_>>().range(from..=to) {
            all.entry(*d).or_default().push(words);
        }
    }
    all
}

/// The new places that move the item at `from` to `to`, in a list as it is shown. Only that one changes unless its new
/// neighbours leave no number free, because a change here can beat an edit of the same item elsewhere.
pub fn moved(l: &[&Item], from: usize, to: usize) -> HashMap<String, i64> {
    const GAP: i64 = 1000;
    let mut new = HashMap::new();
    if from == to || from >= l.len() || to >= l.len() {
        return new;
    }
    let mut rest = l.to_vec();
    let i = rest.remove(from);
    let before = to.checked_sub(1).map(|b| rest[b].place());
    let after = rest.get(to).map(|x| x.place());
    let place = match (before, after) {
        (None, Some(a)) => a.saturating_sub(GAP),
        (Some(b), None) => b.saturating_add(GAP),
        (Some(b), Some(a)) if a.saturating_sub(b) > 1 => b + (a - b) / 2,
        (Some(b), _) => {
            let mut last = b.saturating_add(1);
            let place = last;
            for x in &rest[to..] {
                if x.place() > last {
                    break;
                }
                last = last.saturating_add(1);
                new.insert(x.id.clone(), last);
            }
            place
        }
        (None, None) => return new,
    };
    new.insert(i.id.clone(), place);
    new
}

/// The tags in some words, such as #work. #6 is a size and not a tag.
pub fn tags(s: &str) -> BTreeSet<String> {
    s.split_whitespace()
        .filter_map(|w| w.strip_prefix('#'))
        .map(|w| w.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).next().unwrap_or(""))
        .filter(|w| w.chars().any(char::is_alphabetic))
        .map(|w| format!("#{}", w.to_lowercase()))
        .collect()
}

/// Whether every word of a search is somewhere in some text. A whole tag, such as #work, finds only itself.
pub fn matches(s: &str, search: &str) -> bool {
    let (t, own) = (s.to_lowercase(), tags(s));
    let whole = |w: &str| tags(w).first().is_some_and(|t| t == w);
    search
        .to_lowercase()
        .split_whitespace()
        .all(|w| if whole(w) { own.contains(w) } else { t.contains(w) })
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
        self.put(note, text, None, None, now)
    }

    pub fn add_task(&mut self, p: &Plan, now: i64) -> bool {
        self.put(false, &p.text, p.due, p.repeat, now)
    }

    fn put(&mut self, note: bool, text: &str, due: Option<Due>, repeat: Option<Repeat>, now: i64) -> bool {
        let text = tidy(note, text);
        if text.is_empty() {
            return false;
        }
        // Later than every other, so that it goes last even if a clock was wrong once.
        let made = self.items.iter().map(|i| i.made.max(i.place()) + 1).max().unwrap_or(0).max(now);
        let id = uuid::Uuid::new_v4().to_string();
        let mut item = Item {
            id: id.clone(),
            note,
            text,
            done: false,
            made,
            changed: now,
            gone: false,
            extra: vec![],
        };
        item.time(due, repeat, None);
        self.items.push(item);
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

    /// One that repeats isn't marked as done but moves on to its next time. It stays one item, so two devices can't
    /// make two of the next. Ticking it again the same day puts it back. `at` is the time here, for the user.
    pub fn tick(&mut self, id: &str, now: i64, at: NaiveDateTime) -> bool {
        let Some(i) = self.get(id).filter(|i| !i.note) else {
            return false;
        };
        let what = if i.done || i.resting(at.date()) { "unticked task" } else { "ticked task" };
        let (Some(due), Some(repeat), false) = (i.due(), i.repeat(), i.done) else {
            return self.change(what, &[id], now, |i| {
                i.done = !i.done;
                if i.done {
                    i.finish(at.date())
                } else {
                    i.unfinish(None)
                }
            });
        };
        if let (Repeat::Target(_, span), true) = (repeat, i.resting(at.date())) {
            let (due, slot) = match i.last() {
                Some((day, due, slot)) if day == at.date() => (due, slot),
                _ => (Due::day(span.end(at.date())), None),
            };
            return self.change(what, &[id], now, |i| {
                i.time(Some(due), Some(repeat), slot);
                i.unfinish_all(at.date());
            });
        }
        if let Some((_, due, slot)) = i.last().filter(|_| i.resting(at.date())) {
            return self.change(what, &[id], now, |i| {
                i.time(Some(due), Some(repeat), slot);
                i.unfinish(Some(at.date()));
            });
        }
        let slot = i.slot();
        let Some(next) = repeat.next(due, slot, at) else { return false };
        let last = [Some(Due::day(at.date())), Some(due), slot];
        let last: Vec<Value> = last.into_iter().flatten().map(|d| d.to_string().into()).collect();
        self.change(what, &[id], now, |i| {
            i.time(Some(next), Some(repeat), None);
            i.set("last", Some(last.clone().into()));
            i.finish(at.date());
        })
    }

    /// Ticks or unticks one for a day before today. `day_of` is the day here at some time.
    pub fn mark(&mut self, id: &str, day: NaiveDate, now: i64, day_of: impl Fn(i64) -> NaiveDate) -> bool {
        let Some(i) = self.get(id).filter(|i| !i.note) else {
            return false;
        };
        let days = i.days(day_of);
        if days.contains(&day) {
            self.change("unmarked a task for an earlier day", &[id], now, |i| i.undid(day, &days))
        } else {
            self.change("marked a task for an earlier day", &[id], now, |i| i.did(day, &days))
        }
    }

    /// Changes when a task is due and how often. With only a time, one that repeats moves just this once.
    pub fn plan(&mut self, id: &str, p: Option<&Plan>, now: i64) -> bool {
        let Some(i) = self.get(id).filter(|i| !i.note) else {
            return false;
        };
        let (due, mut repeat) = p.map_or((None, None), |p| (p.due, p.repeat));
        let mut slot = None;
        if let (Some(d), None, Some(r)) = (due, repeat, i.repeat()) {
            repeat = Some(r);
            slot = i.slot().or(i.due()).filter(|s| *s != d);
        }
        self.change("changed when a task is due", &[id], now, |i| i.time(due, repeat, slot))
    }

    pub fn pin(&mut self, id: &str, now: i64) -> bool {
        let Some(i) = self.get(id) else { return false };
        let what = if i.pinned() { "unpinned" } else { "pinned" };
        self.change(what, &[id], now, |i| {
            let on = i.pinned();
            i.set("pinned", (!on).then_some(Value::Bool(true)))
        })
    }

    /// Moves one up or down among those it is shown with: past a pinned or a ticked one it would spring back.
    pub fn shift(&mut self, id: &str, by: isize, now: i64, today: NaiveDate) -> bool {
        let Some(i) = self.get(id) else { return false };
        let near: Vec<&Item> = live(&self.items, i.note)
            .into_iter()
            .filter(|x| x.pinned() == i.pinned() && x.ticked(today) == i.ticked(today))
            .collect();
        let from = near.iter().position(|x| x.id == id);
        let Some((from, to)) = from.and_then(|f| Some((f, f.checked_add_signed(by)?))) else {
            return false;
        };
        let new = moved(&near, from, to);
        let ids: Vec<&str> = new.keys().map(String::as_str).collect();
        self.change("moved", &ids, now, |i| i.set("place", new.get(&i.id).map(|p| (*p).into())))
    }

    /// The words and details go too: only the fact that it was deleted is kept.
    pub fn delete(&mut self, id: &str, now: i64) -> bool {
        let Some(i) = self.get(id) else { return false };
        let what = if i.note { "deleted note" } else { "deleted task" };
        self.change(what, &[id], now, wipe)
    }

    /// Takes ticked tasks off the list. Unlike one that was deleted, what it was and when it was done stay known.
    pub fn clear_ticked(&mut self, now: i64, day_of: impl Fn(i64) -> NaiveDate) -> bool {
        let ids: Vec<String> = live(&self.items, false).iter().filter(|i| i.done).map(|i| i.id.clone()).collect();
        self.change("cleared ticked tasks", &ids.iter().map(String::as_str).collect::<Vec<_>>(), now, |i| {
            let (days, most, was) = (i.days(&day_of), i.most(), std::mem::take(&mut i.text));
            wipe(i);
            i.set("was", Some(was.into()));
            i.set_finished(&days, most);
        })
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
