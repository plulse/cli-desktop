//! The shared file, with a made-up folder in place of Filen's.
use cli_core::notes::*;
use cli_core::sync::*;
use std::fs;
use std::path::PathBuf;

const T: i64 = 1_800_000_000_000;

struct Desk {
    _dir: tempfile::TempDir,
    own: PathBuf,
    file: PathBuf,
    book: Book,
    store: Store,
    sync: Sync,
    now: i64,
}

impl Desk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (own, cloud) = (dir.path().join("own"), dir.path().join("cloud"));
        fs::create_dir(&cloud).unwrap();
        let file = cloud.join("cli-notes.json");
        Sync::create(&file).unwrap();
        let (store, items) = Store::open(&own).unwrap();
        Desk {
            _dir: dir,
            own,
            sync: Sync::new(Some(file.clone())),
            file,
            book: Book::new(items),
            store,
            now: T,
        }
    }
    fn add(&mut self, t: &str) {
        self.book.add(false, t, self.now);
        self.store.save(&self.book.items, self.now).unwrap();
        self.sync.changed(self.now);
        self.check();
    }
    fn check(&mut self) -> bool {
        self.sync.check(&mut self.book, &self.store, self.now)
    }
    fn later(&mut self, ms: i64) {
        self.now += ms;
        if self.sync.due(self.now) {
            self.check();
        }
    }
    fn cloud(&self) -> Vec<Item> {
        Sync::look(&self.file).unwrap()
    }
    fn mine(&self) -> Vec<String> {
        words(&self.book.items)
    }
}
fn words(l: &[Item]) -> Vec<String> {
    live(l, false).iter().map(|i| i.text.clone()).collect()
}
fn item(id: &str, text: &str, changed: i64) -> Item {
    Item {
        id: id.into(),
        note: false,
        text: text.into(),
        done: false,
        made: 1,
        changed,
        gone: false,
        extra: vec![],
    }
}

#[test]
fn saved_only_once_seen_back() {
    let mut d = Desk::new();
    d.add("check welds");
    assert_eq!(words(&d.cloud()), ["check welds"]);
    assert_eq!(d.sync.state(), State::Saving);
    d.later(19_000);
    assert_eq!(d.sync.state(), State::Saving);
    d.later(2_000);
    assert_eq!(d.sync.state(), State::Saved(T + 21_000));
    // Another device adds one, and nothing needs writing back.
    let mut l = d.cloud();
    l.push(item("desk", "from the phone", T));
    fs::write(&d.file, write(&l)).unwrap();
    let was = fs::metadata(&d.file).unwrap().modified().unwrap();
    assert!(d.check());
    assert_eq!(d.mine(), ["from the phone", "check welds"]);
    assert_eq!(fs::metadata(&d.file).unwrap().modified().unwrap(), was);
}

#[test]
fn an_older_download_does_not_undo_a_change() {
    let mut d = Desk::new();
    d.add("one");
    let old = fs::read(&d.file).unwrap();
    d.add("two");
    fs::write(&d.file, &old).unwrap();
    d.later(21_000);
    assert_eq!(words(&d.cloud()), ["one", "two"]);
    d.later(41_000);
    assert!(matches!(d.sync.state(), State::Saved(_)));
}

#[test]
fn says_so_when_changes_never_stick() {
    let mut d = Desk::new();
    let old = fs::read(&d.file).unwrap();
    d.add("important");
    for _ in 0..3 {
        fs::write(&d.file, &old).unwrap();
        d.later(61_000);
    }
    assert!(
        d.sync.words().starts_with("not saved to cli-notes.json: the file did not keep the changes"),
        "{}",
        d.sync.words()
    );
    assert_eq!(d.mine(), ["important"]);
    d.later(61_000);
    d.later(61_000);
    assert_eq!(words(&d.cloud()), ["important"], "it goes on trying");
    assert!(matches!(d.sync.state(), State::Saved(_)));
}

#[test]
fn conflict_copies_are_joined_and_left_alone() {
    let mut d = Desk::new();
    d.add("mine");
    let dir = d.file.parent().unwrap().to_path_buf();
    let copy = dir.join("cli-notes (conflict 2027-01-05).json");
    let text = write(&[item("c", "only in the copy", T - 5), item("old", "deleted long ago", T - YEAR - 5)]);
    fs::write(&copy, &text).unwrap();
    fs::write(dir.join("cli-notes shopping.json"), "milk").unwrap();
    fs::write(dir.join("other.json"), write(&[item("o", "someone else's", T)])).unwrap();
    d.check();
    assert_eq!(d.mine(), ["only in the copy", "mine"]);
    assert_eq!(words(&d.cloud()), d.mine());
    assert_eq!(fs::read_to_string(&copy).unwrap(), text);
    let id = d.book.items.iter().find(|i| i.text == "only in the copy").unwrap().id.clone();
    d.book.delete(&id, d.now);
    d.check();
    assert_eq!(d.mine(), ["mine"], "the copy does not bring back what was deleted");
}

#[test]
fn wrong_missing_and_half_files() {
    let mut d = Desk::new();
    d.add("mine");
    let whole = fs::read(&d.file).unwrap();
    for (text, why) in [
        (&b"my shopping list"[..], "not a notes file"),
        (br#"{"app":"cli-notes","version":2,"items":[]}"#, "newer version"),
        (b"{\"app\":\"cli-notes\",\"version\":1,\"items\":[],\"x\":\"\xff\xff\"}", "can't be read"),
    ] {
        fs::write(&d.file, text).unwrap();
        d.check();
        assert!(d.sync.words().contains(why), "{}", d.sync.words());
        assert_eq!(fs::read(&d.file).unwrap(), text);
    }
    fs::write(&d.file, &whole[..whole.len() - 9]).unwrap();
    d.check();
    assert_eq!(words(&d.cloud()), ["mine"]);
    assert_eq!(fs::read(d.own.join("shared-damaged.json")).unwrap(), &whole[..whole.len() - 9]);
    fs::remove_file(&d.file).unwrap();
    d.check();
    assert!(d.sync.words().contains("could not be reached"));
    assert!(!d.file.exists(), "a missing file may be one that is on its way");
    assert_eq!(d.mine(), ["mine"]);
    assert!(Sync::create(&d.own.join("notes.json")).is_err(), "never over another");
}

#[test]
fn a_shorter_file_leaves_no_tail() {
    let mut d = Desk::new();
    d.add(&"long ".repeat(500));
    let id = d.book.items[0].id.clone();
    d.book.delete(&id, d.now);
    d.sync.changed(d.now);
    d.check();
    assert!(d.cloud()[0].gone);
}

#[test]
fn own_copy_survives_damage() {
    let mut d = Desk::new();
    d.add("one");
    d.add("two");
    for (cut, want) in [("", vec!["one"]), ("{\"app\":\"cli-no", vec!["one"])] {
        fs::write(d.own.join("notes.json"), cut).unwrap();
        assert_eq!(words(&Store::open(&d.own).unwrap().1), want);
    }
    for n in 0..30 {
        d.store.save(&d.book.items, T + n * 24 * 3600 * 1000).unwrap();
    }
    assert_eq!(
        fs::read_dir(&d.own)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("notes-day-"))
            .count(),
        14
    );
    fs::write(d.own.join("notes.json"), "").unwrap();
    fs::write(d.own.join("notes-before.json"), "").unwrap();
    assert_eq!(words(&Store::open(&d.own).unwrap().1), ["one", "two"], "a day's copy");
}

#[test]
fn two_computers_and_a_phone_agree() {
    // Many made-up edits on three devices, with a file that sometimes goes back to an older upload.
    let mut seed = 7u64;
    let mut dice = move |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let mut a = Desk::new();
    let mut all = vec![Desk::new(), Desk::new()];
    for d in &mut all {
        d.file = a.file.clone();
        d.sync = Sync::new(Some(a.file.clone()));
    }
    let mut old = fs::read(&a.file).unwrap();
    for step in 0..600 {
        let k = dice(3) as usize;
        let d = if k == 2 { &mut a } else { &mut all[k] };
        d.now = T + step * 7_000;
        let ids: Vec<String> = live(&d.book.items, false).iter().map(|i| i.id.clone()).collect();
        let pick = ids.get(dice(ids.len().max(1) as u64) as usize).cloned().unwrap_or_default();
        match dice(6) {
            0 | 1 => {
                d.book.add(false, &format!("task {step}"), d.now);
            }
            2 => {
                d.book.tick(&pick, d.now, chrono::DateTime::from_timestamp_millis(d.now).unwrap().naive_utc());
            }
            3 => {
                d.book.edit(&pick, &format!("edit {step}"), d.now);
            }
            4 => {
                d.book.delete(&pick, d.now);
            }
            _ => {
                d.book.undo(d.now);
            }
        }
        d.sync.changed(d.now);
        d.check();
        let f = a.file.clone();
        match dice(8) {
            0 => fs::write(&f, &old).unwrap(),
            1 => old = fs::read(&f).unwrap(),
            _ => {}
        }
    }
    let end = T + 9_000_000;
    for _ in 0..2 {
        for d in std::iter::once(&mut a).chain(&mut all) {
            d.now = end;
            d.sync.changed(end);
            d.check();
        }
    }
    assert!(a.mine().len() > 20);
    for d in &all {
        assert!(same(&a.book.items, &d.book.items));
    }
    assert!(same(&a.book.items, &a.cloud()));
}
