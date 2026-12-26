//! The cases in notes-format/ that every app sharing the file has to pass.
use chrono::NaiveDateTime;
use cli_core::due::{Due, Repeat};
use cli_core::notes::*;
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
