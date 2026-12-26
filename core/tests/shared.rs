//! The cases in notes-format/ that every app sharing the file has to pass.
use cli_core::notes::*;
use serde_json::{json, Value};

fn cases(f: &str) -> Vec<Value> {
    let p = format!("{}/../notes-format/{f}", env!("CARGO_MANIFEST_DIR"));
    let l: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    assert!(l.len() >= 5);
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
