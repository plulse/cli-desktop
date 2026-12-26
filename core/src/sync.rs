//! Keeps this device's copy in step with one file, usually in a folder that Filen's app syncs.
//!
//! That app uploads and downloads in its own time and doesn't say how it went. So:
//! - this device's own copy is saved first, in its own folder, and never depends on the shared file
//! - a change counts as saved only once a later read of the file still has it
//! - other copies that a sync app may leave next to the file are read too, but never changed or deleted
use crate::notes::{self, Book, Item, Read, YEAR};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Seek, Write};
use std::path::{Path, PathBuf};

/// Long enough that ticking three tasks is one save.
const SOON: i64 = 1_500;
const CONFIRM: i64 = 20_000;
const RETRY: i64 = 60_000;
const BIGGEST: u64 = 5_000_000;
const TRIES: u32 = 3;
/// How many days of older copies are kept in this app's own folder.
const DAYS: usize = 14;
const DAY: i64 = 24 * 60 * 60 * 1000;

/// This device's own copy.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// Reads this device's copy. If it is damaged the one before it is used, and the damaged one is put aside.
    pub fn open(dir: &Path) -> io::Result<(Store, Vec<Item>)> {
        fs::create_dir_all(dir)?;
        let s = Store { dir: dir.into() };
        let good = |p: PathBuf| {
            fs::read_to_string(p).ok().and_then(|t| match notes::parse(&t) {
                Ok(Read::Items(l)) => Some(l),
                _ => None,
            })
        };
        let main = s.dir.join("notes.json");
        if let Some(l) = good(main.clone()) {
            return Ok((s, l));
        }
        if main.exists() {
            fs::copy(&main, s.dir.join("notes-damaged.json"))?;
        }
        let mut old = s.kept();
        old.reverse();
        let l = std::iter::once(s.dir.join("notes-before.json")).chain(old).find_map(good).unwrap_or_default();
        Ok((s, l))
    }

    /// Written beside the old one and then swapped in, so there is a whole copy at every moment.
    pub fn save(&self, items: &[Item], now: i64) -> io::Result<()> {
        let (main, new) = (self.dir.join("notes.json"), self.dir.join("notes-new.json"));
        let mut f = File::create(&new)?;
        f.write_all(notes::write(items).as_bytes())?;
        f.sync_all()?;
        drop(f);
        if main.exists() {
            fs::copy(&main, self.dir.join("notes-before.json"))?;
            let day = self.dir.join(format!("notes-day-{:06}.json", now / DAY));
            if !day.exists() {
                fs::copy(&main, day)?;
                let l = self.kept();
                for p in &l[..l.len().saturating_sub(DAYS)] {
                    let _ = fs::remove_file(p);
                }
            }
        }
        fs::rename(&new, &main)
    }

    fn kept(&self) -> Vec<PathBuf> {
        let mut l: Vec<PathBuf> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| name(p).starts_with("notes-day-"))
            .collect();
        l.sort();
        l
    }

    /// Keeps what a broken shared file held before it is filled again.
    fn put_aside(&self, bytes: &[u8]) -> io::Result<()> {
        fs::write(self.dir.join("shared-damaged.json"), bytes)
    }
}

fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// No file chosen. The notes are only on this device.
    Off,
    Saving,
    /// When it was last seen to hold everything.
    Saved(i64),
    /// Why not, and whether something is still waiting to be saved.
    Failed(String, bool),
}

/// The caller runs [`Sync::check`] after a change, when [`Sync::due`] says so, and when the file changes.
#[derive(Default)]
pub struct Sync {
    file: Option<PathBuf>,
    dirty: bool,
    saved: Option<i64>,
    error: Option<String>,
    writes: u32,
    next: Option<i64>,
}

impl Sync {
    pub fn new(file: Option<PathBuf>) -> Self {
        let on = file.is_some();
        Sync {
            file,
            dirty: on,
            next: on.then_some(0),
            ..Default::default()
        }
    }

    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Whether a file can be used, before it is chosen. It is not changed.
    pub fn look(path: &Path) -> Result<Vec<Item>, String> {
        match read(path) {
            Ok(bytes) => decode(&bytes).map(|r| match r {
                Read::Items(l) => l,
                Read::Broken => vec![],
            }),
            Err(e) => Err(e),
        }
    }

    /// Makes an empty notes file, never over one that is there.
    pub fn create(path: &Path) -> Result<(), String> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => "there is a file with that name already".to_string(),
            _ => UNREACHED.to_string(),
        })?;
        f.write_all(notes::write(&[]).as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(|_| UNREACHED.into())
    }

    /// A change was made on this device.
    pub fn changed(&mut self, now: i64) {
        if self.file.is_some() {
            self.dirty = true;
            self.writes = 0;
            self.next = Some(now + SOON);
        }
    }

    pub fn due(&self, now: i64) -> bool {
        self.next.is_some_and(|t| t <= now)
    }

    pub fn state(&self) -> State {
        match (&self.file, &self.error) {
            (None, _) => State::Off,
            (_, Some(e)) => State::Failed(e.clone(), self.dirty),
            _ if self.dirty => State::Saving,
            _ => self.saved.map_or(State::Saving, State::Saved),
        }
    }

    pub fn words(&self) -> String {
        let file = self.file.as_deref().map(name).unwrap_or_default();
        match self.state() {
            State::Off => "kept on this computer only".into(),
            State::Saving => format!("saving to {file}..."),
            State::Saved(_) => format!("{file} saved"),
            State::Failed(e, false) => {
                format!("could not check {file}: {e}. Nothing is waiting to be saved")
            }
            State::Failed(e, true) => {
                format!("not saved to {file}: {e}. Everything is still on this computer")
            }
        }
    }

    /// Reads the file, joins it with this copy, and writes if the file is missing something.
    /// Gives back whether this copy changed.
    pub fn check(&mut self, book: &mut Book, store: &Store, now: i64) -> bool {
        let Some(file) = self.file.clone() else {
            return false;
        };
        self.next = None;
        let mut changed = false;
        let r = self.try_check(&file, book, store, now, &mut changed);
        self.error = r.err();
        if self.error.is_some() {
            self.next = Some(now + RETRY);
        }
        changed
    }

    fn try_check(&mut self, file: &Path, book: &mut Book, store: &Store, now: i64, changed: &mut bool) -> Result<(), String> {
        let bytes = read(file)?;
        let theirs = match decode(&bytes)? {
            Read::Items(l) => l,
            Read::Broken => {
                if !bytes.is_empty() {
                    store.put_aside(&bytes).map_err(|_| UNSAVED.to_string())?;
                }
                vec![]
            }
        };
        *changed = book.join(&theirs, now);
        for l in copies(file) {
            // A deletion this old has been forgotten, so an item this old can't be told from a deleted one.
            let l: Vec<Item> = l
                .into_iter()
                .filter(|i| i.changed > now - YEAR || book.items.iter().any(|m| m.id == i.id))
                .collect();
            *changed |= book.join(&l, now);
        }
        if *changed {
            store.save(&book.items, now).map_err(|_| UNSAVED.to_string())?;
        }
        if notes::same(&book.items, &theirs) {
            (self.dirty, self.writes, self.saved) = (false, 0, Some(now));
            return Ok(());
        }
        self.dirty = true;
        if self.writes >= TRIES {
            self.writes = 0;
            return Err("the file did not keep the changes".into());
        }
        self.writes += 1;
        write(file, notes::write(&book.items).as_bytes()).map_err(|_| UNREACHED.to_string())?;
        self.next = Some(now + CONFIRM * self.writes as i64);
        Ok(())
    }
}

const UNREACHED: &str = "the file could not be reached";
const UNSAVED: &str = "this computer's own copy could not be saved";

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let mut b = vec![];
    File::open(path)
        .and_then(|f| f.take(BIGGEST + 1).read_to_end(&mut b))
        .map_err(|_| UNREACHED.to_string())?;
    if b.len() as u64 > BIGGEST {
        return Err("that file is not a notes file".into());
    }
    Ok(b)
}

fn decode(bytes: &[u8]) -> Result<Read, String> {
    match std::str::from_utf8(bytes) {
        Ok(s) => notes::parse(s),
        // Cut off in the middle of a letter, so it is half a file.
        Err(e) if e.error_len().is_none() => notes::parse(&String::from_utf8_lossy(bytes)),
        Err(_) => Err("something in that file can't be read".into()),
    }
}

/// Written in place, not swapped in. A second file in the folder would be uploaded as well, and a
/// sync app may take a swap for a deletion. If this is cut short, the file counts as half written and is filled again.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).open(path)?;
    f.rewind()?;
    f.write_all(bytes)?;
    f.set_len(bytes.len() as u64)?;
    f.sync_all()
}

/// Items in other copies of the file next to it, such as "cli-notes (1).json" or "cli-notes conflict.json".
fn copies(file: &Path) -> Vec<Vec<Item>> {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let Some(dir) = file.parent() else {
        return vec![];
    };
    let mut l: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p != file && p.is_file() && name(p).to_lowercase().starts_with(&stem))
        .collect();
    l.sort();
    l.iter()
        .take(50)
        .filter_map(|p| read(p).ok())
        .filter_map(|b| match decode(&b) {
            Ok(Read::Items(l)) => Some(l),
            _ => None,
        })
        .collect()
}
