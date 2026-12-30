//! How often a repeating task was done in a row, and the weekly review. notes-format/README.md has the rules, under
//! Streaks and Weekly review.
use crate::due::{Due, Span};
use crate::notes::{self, Item, Progress};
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
    /// With a target, `now` and `best` count weeks or months that reached it.
    target: Option<Progress>,
}

impl Streak {
    /// None if it doesn't repeat. `day_of` is the day here at some time.
    pub fn of(i: &Item, today: NaiveDate, day_of: impl Fn(i64) -> NaiveDate) -> Option<Self> {
        let (repeat, due) = (i.repeat()?, i.due()?);
        let mut ticked = i.days(&day_of);
        let kept = ticked.len();
        ticked.dedup();
        ticked.retain(|d| *d <= today);
        if let Some(p) = i.progress(today) {
            return Some(Streak::reached(p, ticked, kept, today));
        }
        // Each day it falls on starts a stretch that lasts until the next one.
        let on = repeat.around(i.slot().unwrap_or(due).at.date(), *ticked.first().unwrap_or(&today), today);
        let at = |d: NaiveDate| on.iter().rposition(|o| *o <= d);
        let here = at(today)?;
        let mut full = vec![false; on.len() + 1];
        let made = day_of(i.made);
        let first = ticked.iter().find(|d| **d >= made);
        for d in &ticked {
            // A second tick before the next one is due counts for that one. So does the first one since the task was
            // made, if the day before it is older than the task.
            let k = at(*d)?;
            let early = Some(d) == first && on[k] < made;
            let k = if full[k] || early { k + 1 } else { k };
            full[k] = true;
        }
        let end = if full[here + 1] { here + 2 } else { here + usize::from(full[here]) };
        let now = full[..end].iter().rev().take_while(|f| **f).count();
        let best = full.split(|f| !f).map(<[bool]>::len).max().unwrap_or(0);
        let first = full.iter().position(|f| *f).unwrap_or(on.len());
        Some(Streak {
            now,
            best,
            more: kept >= notes::MOST && end - now <= first,
            missed: (first..here).filter(|k| !full[*k]).map(|k| on[k]).collect(),
            open: (!full[here] && due.at.date() <= today).then(|| on[here]),
            ticked,
            target: None,
        })
    }

    fn reached(p: Progress, ticked: Vec<NaiveDate>, kept: usize, today: NaiveDate) -> Self {
        let here = p.span.first(today);
        let start = p.span.first(*ticked.first().unwrap_or(&today));
        // Every week or month from the first with a tick in it, and whether it reached the target.
        let mut all: Vec<(NaiveDate, bool)> = vec![];
        let mut left = &ticked[..];
        let mut d = start;
        while d <= here {
            let n = left.partition_point(|t| *t <= p.span.end(d));
            all.push((d, n >= p.times as usize));
            left = &left[n..];
            d = p.span.end(d) + TimeDelta::days(1);
        }
        // This one breaks nothing while it is still open.
        let closed = &all[..all.len() - usize::from(!all[all.len() - 1].1)];
        let now = closed.iter().rev().take_while(|w| w.1).count();
        // The oldest days may be gone, so the first week or month can look emptier than it was.
        let cut = kept == notes::MOST || kept >= notes::MANY;
        Streak {
            now,
            best: all.split(|w| !w.1).map(<[_]>::len).max().unwrap_or(0),
            more: cut && now > 0 && closed.len() - now <= 1,
            missed: vec![],
            open: None,
            ticked,
            target: Some(p),
        }
    }

    /// Whether it was never ticked.
    pub fn none(&self) -> bool {
        match self.target {
            Some(_) => self.ticked.is_empty(),
            None => self.best == 0,
        }
    }

    pub fn words(&self) -> String {
        if self.none() {
            return "not ticked yet".into();
        }
        if let Some(p) = self.target.filter(|_| self.best == 0) {
            return format!("{p}, no full {} yet", p.span);
        }
        let far = self.target.map_or(String::new(), |p| format!(", {p}"));
        format!("{}, best {}{far}", self.short(), self.best)
    }

    /// Without the best.
    pub fn short(&self) -> String {
        if self.none() {
            return self.words();
        }
        if let Some(p) = self.target.filter(|_| self.best == 0) {
            return p.to_string();
        }
        let of = self
            .target
            .map_or(String::new(), |p| format!(" {}{}", p.span, if self.now == 1 { "" } else { "s" }));
        format!("{}{of}{} in a row", self.now, if self.more { " or more" } else { "" })
    }

    /// What the marks in `weeks` mean.
    pub fn key(&self) -> &'static str {
        match self.target {
            Some(_) => "x done",
            None => "x done, - missed, o still to do",
        }
    }

    /// The last five weeks, each with its Monday: x for a day it was ticked, - for one missed, o for one still to do.
    /// With a weekly target, how far each week got comes after it.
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
        let far = |m: NaiveDate| match self.target {
            Some(p) if p.span == Span::Week => {
                let n = self.ticked.iter().filter(|d| Span::Week.first(**d) == m).count();
                format!("  {n}/{}", p.times)
            }
            _ => String::new(),
        };
        let week = |m: NaiveDate| {
            let marks: Vec<&str> = (0..7).map(|n| mark(m + TimeDelta::days(n))).collect();
            (m, marks.join(" ") + &far(m))
        };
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
        let mut open: Vec<(Due, &Item)> = open.filter_map(|i| Some((i.when(today)?, i))).collect();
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
            let when = |d: &Due, i: &Item| match i.progress(now.date()) {
                Some(p) => p.to_string(),
                None => {
                    let every = i.repeat().map_or(String::new(), |r| format!("{}, ", r.words()));
                    let on = d.words(now);
                    format!("{every}{}", on.trim_start_matches("overdue, ").trim_start_matches("due "))
                }
            };
            l.iter().map(|(d, i)| format!("[ ] {}, {}", i.text, when(d, i))).collect()
        };
        [
            part("done in the last 7 days", self.done.iter().map(|d| format!("[x] {}", Week::said(d))).collect()),
            part("overdue", open(&self.overdue)),
            part("due in the next 7 days", open(&self.next)),
        ]
        .join("\n\n")
    }
}
