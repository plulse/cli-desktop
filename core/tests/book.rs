use chrono::{NaiveDate, NaiveDateTime};
use cli_core::due::Plan;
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
    assert!(b.tick(&two, 20, noon()) && b.edit(&two, "2 words", 21) && b.delete(&two, 22));
    assert_eq!(words(&b, false), ["first", "last"]);
    assert!(!write(&b.items).contains("words"), "a deletion keeps no words");
    assert!(!b.edit(&two, "ghost", 23) && !b.tick(&two, 23, noon()));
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
    b.tick(&i, 2, noon());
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
    assert!(!b.clear_ticked(2, |_| noon().date()));
    let (x, y) = (id(&b, "a"), id(&b, "c"));
    b.tick(&x, 3, noon());
    b.tick(&y, 3, noon());
    assert!(b.clear_ticked(4, |_| noon().date()));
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

fn noon() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2027, 1, 4).unwrap().and_hms_opt(12, 0, 0).unwrap()
}

#[test]
fn repeating() {
    let mut b = Book::default();
    b.add_task(&Plan::split("bins #home every tue", noon()), 1);
    let i = id(&b, "bins #home");
    let details = |b: &Book| write(&b.items).split("\"deleted\":false").nth(1).unwrap().trim_end_matches("}]}").to_string();
    assert_eq!(details(&b), r#","due":"2027-01-05","repeat":"1 week""#);
    b.plan(&i, Plan::typed("wed 9am", noon()).as_ref(), 2);
    assert_eq!(
        details(&b),
        r#","due":"2027-01-06T09:00","repeat":"1 week","slot":"2027-01-05""#,
        "just this one"
    );
    b.plan(&i, Plan::typed("5 jan", noon()).as_ref(), 3);
    assert_eq!(details(&b), r#","due":"2027-01-05","repeat":"1 week""#, "moved back");
    b.tick(&i, 4, noon());
    assert!(b.items[0].resting(noon().date()) && !b.items[0].done);
    assert!(!b.clear_ticked(5, |_| noon().date()), "one that rests is not cleared away");
    b.undo(6);
    assert_eq!(details(&b), r#","due":"2027-01-05","repeat":"1 week""#);
    b.plan(&i, None, 7);
    assert_eq!(details(&b), "");
    b.tick(&i, 8, noon());
    assert!(b.items[0].done);
}

/// Turning one that repeats into a target and back, with a time for just the next one between.
#[test]
fn a_target_keeps_only_its_own() {
    let mut b = Book::default();
    b.add_task(&Plan::split("gym every day", noon()), 1);
    let i = id(&b, "gym");
    let details = |b: &Book| write(&b.items).split("\"deleted\":false").nth(1).unwrap().trim_end_matches("}]}").to_string();
    let today = noon().date();
    b.tick(&i, 2, noon());
    b.plan(&i, Plan::typed("3 times a week", noon()).as_ref(), 3);
    assert_eq!(details(&b), r#","due":"2027-01-10","finished":["2027-01-04"],"repeat":"1 week","target":3"#);
    assert!(b.items[0].ticked(today), "ticks stay");
    b.plan(&i, Plan::typed("wed 6am", noon()).as_ref(), 4);
    assert_eq!(
        details(&b),
        r#","due":"2027-01-06T06:00","finished":["2027-01-04"],"repeat":"1 week","slot":"2027-01-10","target":3"#
    );
    assert_eq!(b.items[0].progress(today).unwrap().to_string(), "1/3 this week");
    b.plan(&i, Plan::typed("every day", noon()).as_ref(), 5);
    assert_eq!(details(&b), r#","due":"2027-01-04","finished":["2027-01-04"],"repeat":"1 day""#);
    b.plan(&i, None, 6);
    assert_eq!(details(&b), r#","finished":["2027-01-04"]"#);
}

/// 100 days would be only 14 weeks of every day.
#[test]
fn a_target_keeps_more_days() {
    let mut b = Book::default();
    b.add_task(&Plan::split("gym 7 times a week", noon()), 1);
    let i = id(&b, "gym");
    for n in 0..410 {
        assert!(b.tick(&i, 2, noon() + chrono::TimeDelta::days(n)));
    }
    assert_eq!(b.items[0].days(|_| panic!()).len(), 400);
}

#[test]
fn details_from_elsewhere_stay() {
    let file = r#"{"app":"cli-notes","version":1,"items":[{"id":"a","kind":"task","text":"bins","done":true,"made":1,"changed":1,"deleted":false,"due":"2027-01-05","new":["x",1],"repeat":"1 week","slot":15}]}"#;
    let Read::Items(l) = parse(file).unwrap() else { panic!() };
    let mut b = Book::new(l);
    // An older program ticked it. Putting that right changes nothing else.
    assert!(b.tick("a", 5, noon()) && !b.items[0].done);
    assert!(b.pin("a", 6) && b.edit("a", "bins out", 7));
    let s = write(&b.items);
    assert!(
        s.contains(r#""due":"2027-01-05","new":["x",1],"pinned":true,"repeat":"1 week","slot":15}"#),
        "{s}"
    );
}

#[test]
fn pins_and_moves() {
    let mut b = Book::default();
    for t in ["one", "two", "three", "four"] {
        b.add(false, t, 1);
    }
    let today = noon().date();
    let (one, three, four) = (id(&b, "one"), id(&b, "three"), id(&b, "four"));
    assert!(b.shift(&three, -1, 2, today));
    assert_eq!(words(&b, false), ["one", "three", "two", "four"]);
    assert!(!b.shift(&one, -1, 3, today) && !b.shift(&four, 1, 3, today));
    b.pin(&four, 4);
    assert_eq!(words(&b, false), ["four", "one", "three", "two"]);
    assert!(!b.shift(&four, 1, 5, today), "a pinned one stays above the rest");
    b.tick(&three, 6, noon());
    b.shift(&one, 1, 7, today);
    assert_eq!(words(&b, false), ["four", "x three", "two", "one"], "it passes over a ticked one");
    for _ in 0..4 {
        b.undo(8);
    }
    assert_eq!(words(&b, false), ["one", "two", "three", "four"]);
    b.add(false, "five", 9);
    assert_eq!(words(&b, false).last().unwrap(), "five");
}

#[test]
fn finding_tags() {
    let l: Vec<String> = tags("#Work bolts #6 a#b #site-2, #6mm\n#ünï").into_iter().collect();
    assert_eq!(l, ["#6mm", "#site-2", "#work", "#ünï"]);
}

#[test]
fn what_was_done() {
    let today = noon().date();
    let day = |_| today;
    let mut b = Book::default();
    for t in ["a", "b", "c", "d"] {
        b.add(false, t, 1);
    }
    let ids: Vec<String> = ["a", "b", "c"].iter().map(|t| id(&b, t)).collect();
    for i in &ids {
        b.tick(i, 2, noon());
    }
    b.tick(&ids[1], 3, noon());
    let done_on = |b: &Book| done(&b.items, today, today, day).get(&today).map(|l| l.join(" ")).unwrap_or_default();
    assert_eq!(done_on(&b), "a c", "unticked again");
    b.clear_ticked(4, day);
    assert_eq!(done_on(&b), "a c", "cleared away");
    assert_eq!(words(&b, false), ["b", "d"]);
    b.undo(5);
    b.delete(&ids[0], 6);
    assert_eq!(done_on(&b), "c", "deleted");
    assert!(done(&b.items, today.succ_opt().unwrap(), today.succ_opt().unwrap(), day).is_empty());
    // Ticked by something that doesn't write it down.
    b.items.iter_mut().for_each(|i| i.extra.clear());
    assert_eq!(done_on(&b), "c");
}
