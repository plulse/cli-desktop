use cli_core::notes::*;

fn words(b: &Book, note: bool) -> Vec<String> {
    live(&b.items, note)
        .iter()
        .map(|i| format!("{}{}", if i.done { "x " } else { "" }, i.text))
        .collect()
}
fn id(b: &Book, text: &str) -> String {
    b.items.iter().find(|i| i.text == text).unwrap().id.clone()
}

#[test]
fn changes_and_undo() {
    let mut b = Book::default();
    for (n, t) in ["first", " two   words ", "last"].iter().enumerate() {
        assert!(b.add(false, t, 10 - n as i64), "a clock that goes back doesn't change the order");
    }
    assert!(!b.add(false, "  ", 11));
    assert_eq!(words(&b, false), ["first", "two words", "last"]);
    let two = id(&b, "two words");
    assert!(b.tick(&two, 20) && b.edit(&two, "2 words", 21) && b.delete(&two, 22));
    assert_eq!(words(&b, false), ["first", "last"]);
    assert!(!write(&b.items).contains("words"), "a deletion keeps no words");
    assert!(!b.edit(&two, "ghost", 23) && !b.tick(&two, 23));
    for want in ["x 2 words", "x two words", "two words"] {
        assert!(b.undo(30).unwrap().1);
        assert_eq!(words(&b, false)[1], want);
    }
    assert_eq!(b.undo(31).unwrap().0, "added task");
    assert_eq!(words(&b, false), ["first", "two words"]);
    let l: Vec<i64> = b.items.iter().map(|i| i.changed).collect();
    b.undo(1);
    b.undo(1);
    assert!(b.items.iter().zip(l).all(|(i, was)| i.changed >= was), "never goes back");
    assert!(b.undo(1).is_none() && words(&b, false).is_empty());
}

#[test]
fn undo_leaves_a_later_change_from_elsewhere() {
    let mut b = Book::default();
    b.add(false, "plate", 1);
    let i = id(&b, "plate");
    b.tick(&i, 2);
    let mut theirs = b.items.clone();
    theirs[0].text = "plate, 6 mm".into();
    theirs[0].changed = 50;
    assert!(b.join(&theirs, 60));
    assert_eq!(b.undo(70), Some(("ticked task".into(), false)));
    assert_eq!(words(&b, false), ["x plate, 6 mm"]);
}

#[test]
fn lines_and_details_are_kept() {
    let Read::Items(l) = parse(r#"{"app":"cli-notes","version":1,"items":[{"id":"a","kind":"note","text":"one\n  two","done":false,"made":1,"changed":1,"deleted":false,"future":[1,"a/b"],"place":7}]}"#).unwrap() else { panic!() };
    let mut b = Book::new(l);
    b.edit("a", "one\r\n  two\nthree\n", 5);
    assert_eq!(b.items[0].text, "one\n  two\nthree");
    assert!(write(&b.items).contains(r#""future":[1,"a\/b"],"place":7"#));
    b.delete("a", 6);
    assert!(b.items[0].extra.is_empty());
    b.undo(7);
    assert_eq!(b.items[0].extra.len(), 2);
}

#[test]
fn clearing_ticked() {
    let mut b = Book::default();
    for t in ["a", "b", "c"] {
        b.add(false, t, 1);
    }
    assert!(!b.clear_ticked(2));
    let (x, y) = (id(&b, "a"), id(&b, "c"));
    b.tick(&x, 3);
    b.tick(&y, 3);
    assert!(b.clear_ticked(4));
    assert_eq!(words(&b, false), ["b"]);
    b.undo(5);
    assert_eq!(words(&b, false), ["x a", "b", "x c"]);
}

#[test]
fn files_that_are_not_ours() {
    for bad in [
        "my shopping list",
        "{}",
        r#"{"version":1,"app":"cli-notes"}"#,
        r#"{"app":"cli-notes","version":2,"items":[]}"#,
        r#"{"app":"cli-notes","version":1,"items":[{"id":"a"}]}"#,
        r#"{"app":"cli-notes","version":1,"items":[{"id":"a","kind":"event","text":"","done":false,"made":1,"changed":1,"deleted":false}]}"#,
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    for broken in ["", " \n", r#"{"app":"cli-notes","version":1,"items":[{"id":"#] {
        assert_eq!(parse(broken).unwrap(), Read::Broken, "{broken}");
    }
}

#[test]
fn a_repeating_task_is_not_ticked_as_done() {
    let file = |done| {
        format!(
            r#"{{"app":"cli-notes","version":1,"items":[{{"id":"a","kind":"task","text":"bins","done":{done},"made":1,"changed":1,"deleted":false,"due":"2027-01-05","repeat":"1 week","slot":"2027-01-04"}}]}}"#
        )
    };
    let read = |s: String| match parse(&s).unwrap() {
        Read::Items(i) => Book::new(i),
        r => panic!("{r:?}"),
    };
    let mut b = read(file(false));
    let before = write(&b.items);
    assert!(!b.tick("a", 5));
    assert_eq!(write(&b.items), before);
    assert!(b.edit("a", "bins out", 6));
    let after = write(&b.items);
    assert!(after.contains(r#""repeat":"1 week""#) && after.contains(r#""slot":"2027-01-04""#), "{after}");
    // One that an older program ticked can be put right.
    let mut b = read(file(true));
    assert!(b.tick("a", 5) && !b.items[0].done);
}
