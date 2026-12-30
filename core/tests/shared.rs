//! The cases in notes-format/ that every app sharing the file has to pass.
use chrono::{NaiveDate, NaiveDateTime};
use cli_core::due::{Due, Repeat};
use cli_core::notes::*;
use cli_core::streak::{Streak, Week};
use serde_json::{json, Value};

fn cases(f: &str) -> Vec<Value> {
    let p = format!("{}/../notes-format/{f}", env!("CARGO_MANIFEST_DIR"));
    let l: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    assert!(!l.is_empty());
    l
}

fn items(v: &Value) -> Vec<Item> {
    match parse(&json!({"app": "cli-notes", "version": 1, "items": v}).to_string()).unwrap() {
        Read::Items(l) => l,
        Read::Broken => panic!(),
    }
}

#[test]
fn joining() {
    for c in cases("cases.json") {
        let (a, b, want, now) = (items(&c["a"]), items(&c["b"]), items(&c["merged"]), c["now"].as_i64().unwrap());
        assert_eq!(merge(&a, &b, now), want, "{}", c["name"]);
        assert_eq!(merge(&b, &a, now), want, "{}, swapped", c["name"]);
        assert_eq!(parse(&write(&want)).unwrap(), Read::Items(want), "{}, written and read", c["name"]);
    }
}

#[test]
fn order() {
    for c in cases("shown.json") {
        let l = items(&c["items"]);
        let got: Vec<&str> = live(&l, false).iter().map(|i| i.id.as_str()).collect();
        assert_eq!(json!(got), c["shown"], "{}", c["name"]);
    }
}

fn at(v: &Value) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(v.as_str().unwrap(), "%Y-%m-%dT%H:%M").unwrap()
}

#[test]
fn moving() {
    for c in cases("moves.json") {
        let l: Vec<Value> = (0..)
            .zip(c["places"].as_array().unwrap())
            .map(|(n, p)| json!({"id": format!("{n}"), "kind": "task", "text": "x", "done": false, "made": 1, "changed": 1, "deleted": false, "place": p}))
            .collect();
        let l = items(&json!(l));
        let (from, to) = (c["from"].as_u64().unwrap() as usize, c["to"].as_u64().unwrap() as usize);
        let new = moved(&live(&l, false), from, to);
        let mut order = live(&l, false);
        let i = order.remove(from);
        order.insert(to, i);
        let got: Vec<i64> = order.iter().map(|i| new.get(&i.id).copied().unwrap_or(i.place())).collect();
        assert_eq!(json!(got), c["result"], "{}", c["name"]);
    }
}

#[test]
fn next_times() {
    for c in cases("repeats.json") {
        let due = |k: &str| c[k].as_str().map(|s| Due::read(s).unwrap());
        let r = Repeat::read(c["repeat"].as_str().unwrap()).unwrap();
        assert_eq!(r.next(due("due").unwrap(), due("slot"), at(&c["now"])), due("next"), "{}", c["name"]);
    }
}

#[test]
fn ticking() {
    for c in cases("ticks.json") {
        let full = |d: &Value| {
            let mut o = json!({"id": "a", "kind": "task", "text": "x", "done": false, "made": 1, "changed": 1, "deleted": false});
            o.as_object_mut().unwrap().extend(d.as_object().unwrap().clone());
            items(&json!([o])).remove(0)
        };
        let (now, mut want) = (at(&c["now"]), full(&c["after"]));
        want.done = c["ticked"] == true && want.repeat().is_none();
        let mut before = full(&c["before"]);
        before.done = c["done"] == true;
        let mut b = Book::new(vec![before]);
        assert!(b.tick("a", 5, now), "{}", c["name"]);
        want.changed = 5;
        assert_eq!(b.items[0], want, "{}", c["name"]);
        assert_eq!(json!(b.items[0].ticked(now.date())), c["ticked"], "{}", c["name"]);
    }
}

#[test]
fn earlier_days() {
    for c in cases("earlier.json") {
        let full = |d: &Value, done: &Value, changed: i64| {
            let mut o = json!({"id": "a", "kind": "task", "text": "x", "done": done == true, "made": 1, "changed": changed, "deleted": false});
            o.as_object_mut().unwrap().extend(d.as_object().unwrap().clone());
            items(&json!([o])).remove(0)
        };
        let mut b = Book::new(vec![full(&c["before"], &c["done"], 1)]);
        let day = Due::read(c["day"].as_str().unwrap()).unwrap().at.date();
        assert!(b.mark("a", day, 5, no_day), "{}", c["name"]);
        assert_eq!(b.items[0], full(&c["after"], &c["ticked"], 5), "{}", c["name"]);
        b.undo(9);
        assert_eq!(b.items[0], full(&c["before"], &c["done"], 9), "{}, undone", c["name"]);
    }
}

#[test]
fn clearing() {
    let day = |_| Due::read("2027-01-05").unwrap().at.date();
    for c in cases("clears.json") {
        let full = |v: &Value, changed: i64| {
            let mut o = v.clone();
            o["changed"] = json!(changed);
            items(&json!([o])).remove(0)
        };
        let mut b = Book::new(vec![full(&c["before"], 1)]);
        assert!(b.clear_ticked(5, day), "{}", c["name"]);
        assert_eq!(b.items[0], full(&c["after"], 5), "{}", c["name"]);
    }
}

fn no_day(_: i64) -> NaiveDate {
    panic!("the days are all written down")
}

#[test]
fn streaks() {
    for c in cases("streaks.json") {
        let mut o = json!({"id": "a", "kind": "task", "text": "x", "done": false, "made": 1, "changed": 1, "deleted": false});
        o.as_object_mut().unwrap().extend(c["task"].as_object().unwrap().clone());
        let today = Due::read(c["today"].as_str().unwrap()).unwrap().at.date();
        let made = c["made"].as_str().map_or(NaiveDate::MIN, |d| Due::read(d).unwrap().at.date());
        let s = Streak::of(&items(&json!([o]))[0], today, |_| made).unwrap();
        assert_eq!(json!(s.words()), c["words"], "{}", c["name"]);
        let weeks: Vec<String> = s.weeks(today).into_iter().map(|w| w.1).collect();
        assert_eq!(json!(weeks), c["weeks"], "{}", c["name"]);
    }
}

#[test]
fn targets() {
    for c in cases("targets.json") {
        let mut o = json!({"id": "a", "kind": "task", "text": "x", "done": false, "made": 1, "changed": 1, "deleted": false});
        o.as_object_mut().unwrap().extend(c["task"].as_object().unwrap().clone());
        let i = items(&json!([o])).remove(0);
        let today = Due::read(c["today"].as_str().unwrap()).unwrap().at.date();
        if c["target"] == false {
            assert_eq!(i.progress(today), None, "{}", c["name"]);
            continue;
        }
        assert_eq!(json!(i.progress(today).unwrap().to_string()), c["said"], "{}", c["name"]);
        assert_eq!(json!(i.when(today).unwrap().to_string()), c["due"], "{}", c["name"]);
        assert_eq!(json!(i.ticked(today)), c["ticked"], "{}", c["name"]);
        let s = Streak::of(&i, today, no_day).unwrap();
        assert_eq!(json!(s.words()), c["words"], "{}", c["name"]);
        let weeks: Vec<String> = s.weeks(today).into_iter().map(|w| w.1).collect();
        assert_eq!(json!(weeks), c["weeks"], "{}", c["name"]);
    }
}

#[test]
fn streaks_of_far_away_dates() {
    let today = Due::read("2027-02-05").unwrap().at.date();
    for due in ["2027-02-05", "2027-06-01", "2020-01-01", "0000-01-01", "9999-12-31"] {
        for repeat in ["1 day", "999 week", "weekday", "mon wed", "1 month 31", "999 month 1"] {
            let i = json!([{"id": "a", "kind": "task", "text": "x", "done": false, "made": 1, "changed": 1, "deleted": false,
                "due": due, "repeat": repeat, "finished": ["2027-02-05"]}]);
            assert_eq!(Streak::of(&items(&i)[0], today, |_| NaiveDate::MIN).unwrap().now, 1, "{due} {repeat}");
        }
    }
}

#[test]
fn weekly_review() {
    for c in cases("week.json") {
        let l = items(&c["items"]);
        let w = Week::of(&l, at(&c["now"]), no_day);
        let texts = |l: &[(Due, &Item)]| json!(l.iter().map(|i| i.1.text.as_str()).collect::<Vec<_>>());
        assert_eq!(json!(w.done.iter().map(Week::said).collect::<Vec<_>>()), c["done"], "{}", c["name"]);
        assert_eq!(texts(&w.overdue), c["overdue"], "{}", c["name"]);
        assert_eq!(texts(&w.next), c["next"], "{}", c["name"]);
    }
}
