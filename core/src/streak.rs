//! How often a repeating task was done in a row, and the weekly review. notes-format/README.md has the rules, under
//! Streaks and Weekly review.
use crate::due::Due;
use crate::notes::{self, Item};
use chrono::{Datelike, NaiveDate, NaiveDateTime, TimeDelta};

#[derive(Debug)]
pub struct Streak {
    pub now: usize,
    pub best: usize,
    /// It reaches as far back as is written down, so there may have been more.
    more: bool,
    ticked: Vec<NaiveDate>,
    missed: Vec<NaiveDate>,
    /// The day it is still to be done for.
    open: Option<NaiveDate>,
}

impl Streak {
    /// None if it doesn't repeat. `day_of` is the day here at some time.
    pub fn of(i: &Item, today: NaiveDate, day_of: impl Fn(i64) -> NaiveDate) -> Option<Self> {
        let (repeat, due) = (i.repeat()?, i.due()?);
        let mut ticked = i.days(day_of);
        let kept = ticked.len();
        ticked.dedup();
        ticked.retain(|d| *d <= today);
        // Each day it falls on starts a stretch that lasts until the next one.
        let on = repeat.around(i.slot().unwrap_or(due).at.date(), *ticked.first().unwrap_or(&today), today);
        let at = |d: NaiveDate| on.iter().rposition(|o| *o <= d);
        let here = at(today)?;
        let mut full = vec![false; on.len() + 1];
        for d in &ticked {
            // A second tick before the next one is due counts for that one.
            let k = at(*d)?;
            let k = if full[k] { k + 1 } else { k };
            full[k] = true;
        }
        let end = if full[here + 1] { here + 2 } else { here + usize::from(full[here]) };
        let now = full[..end].iter().rev().take_while(|f| **f).count();
        let best = full.split(|f| !f).map(<[bool]>::len).max().unwrap_or(0);
        let first = ticked.first().and_then(|d| at(*d)).unwrap_or(on.len());
        Some(Streak {
            now,
            best,
            more: kept >= notes::MOST && end - now <= first,
            missed: (first..here).filter(|k| !full[*k]).map(|k| on[k]).collect(),
            open: (!full[here] && due.at.date() <= today).then(|| on[here]),
            ticked,
        })
    }

    pub fn words(&self) -> String {
        if self.best == 0 {
            return "not ticked yet".into();
        }
        format!("{}, best {}", self.short(), self.best)
    }

    /// Without the best.
    pub fn short(&self) -> String {
        if self.best == 0 {
            return self.words();
        }
        format!("{}{} in a row", self.now, if self.more { " or more" } else { "" })
    }

    /// The last five weeks, each with its Monday: x for a day it was ticked, - for one missed, o for one still to do.
    pub fn weeks(&self, today: NaiveDate) -> Vec<(NaiveDate, String)> {
        let mark = |d: NaiveDate| {
            if self.ticked.contains(&d) {
                "x"
            } else if self.missed.contains(&d) {
                "-"
            } else if self.open == Some(d) {
                "o"
            } else {
                "."
            }
        };
        let monday = today - TimeDelta::days(today.weekday().num_days_from_monday().into());
        let week = |m: NaiveDate| (m, (0..7).map(|n| mark(m + TimeDelta::days(n))).collect::<Vec<_>>().join(" "));
        (0..5).rev().map(|n| week(monday - TimeDelta::weeks(n))).collect()
    }
}

/// What was finished in the last seven days, what is overdue, and what is due in the next seven, both counting today.
pub struct Week<'a> {
    /// In the order they were first done, with how many days.
    pub done: Vec<(&'a str, usize)>,
    pub overdue: Vec<(Due, &'a Item)>,
    pub next: Vec<(Due, &'a Item)>,
}

impl<'a> Week<'a> {
    pub fn of(items: &'a [Item], now: NaiveDateTime, day_of: impl Fn(i64) -> NaiveDate) -> Self {
        let today = now.date();
        let mut done: Vec<(&str, usize)> = vec![];
        for w in notes::done(items, today - TimeDelta::days(6), today, day_of).into_values().flatten() {
            match done.iter_mut().find(|d| d.0 == w) {
                Some(d) => d.1 += 1,
                None => done.push((w, 1)),
            }
        }
        let open = notes::live(items, false).into_iter().filter(|i| !i.done);
        let mut open: Vec<(Due, &Item)> = open.filter_map(|i| Some((i.due()?, i))).collect();
        open.sort_by_key(|(d, _)| d.at);
        let (overdue, mut next): (Vec<_>, Vec<_>) = open.into_iter().partition(|(d, _)| d.late(now));
        next.retain(|(d, _)| (d.at.date() - today).num_days() < 7);
        Week { done, overdue, next }
    }

    /// "sweep, 4 times"
    pub fn said((text, days): &(&str, usize)) -> String {
        if *days > 1 {
            format!("{text}, {days} times")
        } else {
            text.to_string()
        }
    }

    pub fn text(&self, now: NaiveDateTime) -> String {
        let part = |title: &str, l: Vec<String>| format!("{title}\n{}", if l.is_empty() { "nothing".into() } else { l.join("\n") });
        let open = |l: &[(Due, &Item)]| {
            let when = |d: &Due| d.words(now).trim_start_matches("overdue, ").trim_start_matches("due ").to_string();
            l.iter().map(|(d, i)| format!("[ ] {}, {}", i.text, when(d))).collect()
        };
        [
            part("done in the last 7 days", self.done.iter().map(|d| format!("[x] {}", Week::said(d))).collect()),
            part("overdue", open(&self.overdue)),
            part("due in the next 7 days", open(&self.next)),
        ]
        .join("\n\n")
    }
}
