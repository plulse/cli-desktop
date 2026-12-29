//! When a task is due, and how often it comes round. notes-format/README.md has the rules, under Repeating.
use crate::when;
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use regex::Regex;
use std::fmt;
use std::sync::LazyLock;

/// A day, or a day and a time, wherever the user happens to be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Due {
    pub at: NaiveDateTime,
    pub timed: bool,
}

impl fmt::Display for Due {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.at.format(if self.timed { "%Y-%m-%dT%H:%M" } else { "%Y-%m-%d" }))
    }
}

impl Due {
    pub fn day(d: NaiveDate) -> Self {
        Due {
            at: d.and_time(NaiveTime::MIN),
            timed: false,
        }
    }

    /// As written in the file.
    pub fn read(s: &str) -> Option<Self> {
        static FORM: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[0-9]{4}-[0-9]{2}-[0-9]{2}(T[0-9]{2}:[0-9]{2})?$").unwrap());
        if !FORM.is_match(s) {
            return None;
        }
        if s.contains('T') {
            let at = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok()?;
            Some(Due { at, timed: true })
        } else {
            NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().map(Due::day)
        }
    }

    pub fn late(&self, now: NaiveDateTime) -> bool {
        if self.timed {
            self.at < now
        } else {
            self.at.date() < now.date()
        }
    }

    pub fn words(&self, now: NaiveDateTime) -> String {
        let (d, today) = (self.at.date(), now.date());
        let day = match (d - today).num_days() {
            0 => "today".into(),
            1 => "tomorrow".into(),
            -1 => "yesterday".into(),
            _ if d.year() == today.year() => d.format("%a %-d %b").to_string().to_lowercase(),
            _ => d.format("%a %-d %b %Y").to_string().to_lowercase(),
        };
        let time = if self.timed { self.at.format(" %H:%M").to_string() } else { String::new() };
        format!("{}{day}{time}", if self.late(now) { "overdue, " } else { "due " })
    }

    /// Reads a day or time that is all of the text, such as "fri 2pm".
    pub fn typed(s: &str, now: NaiveDateTime) -> Option<Self> {
        let r = when::read(&format!("{s} x"), now).filter(|r| r.what == "x")?;
        Some(Due {
            at: r.start,
            timed: r.end.is_some(),
        })
    }

    /// Splits "order plate fri 2pm" into the task and when it is due.
    /// Sizes such as 3/4 and 6.30 at the end stay in the task unless it says due.
    fn split(s: &str, now: NaiveDateTime) -> (String, Option<Self>) {
        static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[0-9]+[/.][0-9]+$").unwrap());
        let w: Vec<&str> = s.split_whitespace().collect();
        for i in 1..w.len() {
            let said = w[i].eq_ignore_ascii_case("due");
            let end = w[if said { i + 1 } else { i }..].join(" ");
            if end.is_empty() || !said && SIZE.is_match(&end) {
                continue;
            }
            if let Some(d) = Due::typed(&end, now) {
                return (w[..i].join(" "), Some(d));
            }
        }
        (s.into(), None)
    }
}

/// Every so many days, weeks or months, Monday to Friday, or chosen days of the week.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Repeat {
    Days(u32),
    Weeks(u32),
    /// The second is the day of the month, so that the 31st comes back after February.
    Months(u32, u32),
    Weekday,
    /// Two to six days of the week, but not Monday to Friday. The lowest bit is Monday.
    Chosen(u8),
    /// A target: so many times in each week or month, on any days.
    Target(u32, Span),
}
use Repeat::{Chosen, Months, Target, Weekday, Weeks};

/// What a target is counted in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Span {
    Week,
    Month,
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", if *self == Span::Week { "week" } else { "month" })
    }
}

impl Span {
    /// The first and last day of the week or month that a day is in.
    pub fn first(self, d: NaiveDate) -> NaiveDate {
        match self {
            Span::Week => d - TimeDelta::days(d.weekday().num_days_from_monday().into()),
            Span::Month => d - TimeDelta::days(d.day0().into()),
        }
    }
    pub fn end(self, d: NaiveDate) -> NaiveDate {
        match self {
            Span::Week => self.first(d) + TimeDelta::days(6),
            Span::Month => self.first(d) + chrono::Months::new(1) - TimeDelta::days(1),
        }
    }
    /// The last day of the week or month after the one that a day is in.
    pub fn next_end(self, d: NaiveDate) -> NaiveDate {
        self.end(self.end(d) + TimeDelta::days(1))
    }
}

const WEEK: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
/// The name of a day, as part of a pattern.
const NAME: &str = "(?:mon|tues?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:days?)?";

fn chosen(days: u8) -> String {
    let l: Vec<&str> = WEEK.into_iter().enumerate().filter(|(i, _)| days >> i & 1 == 1).map(|(_, d)| d).collect();
    l.join(" ")
}

impl fmt::Display for Repeat {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Repeat::Days(n) => write!(f, "{n} day"),
            Weeks(n) => write!(f, "{n} week"),
            Months(n, d) => write!(f, "{n} month {d}"),
            Weekday => write!(f, "weekday"),
            Chosen(d) => write!(f, "{}", chosen(*d)),
            // The number is a detail of its own.
            Target(_, Span::Week) => write!(f, "1 week"),
            Target(_, Span::Month) => write!(f, "1 month 31"),
        }
    }
}

impl Repeat {
    /// As written in the file.
    pub fn read(s: &str) -> Option<Self> {
        static FORM: LazyLock<Regex> = LazyLock::new(|| Regex::new("^(?:([1-9][0-9]{0,2}) (?:(day)|(week)|month ([1-9]|[12][0-9]|3[01]))|weekday)$").unwrap());
        let Some(m) = FORM.captures(s) else {
            // Monday to Friday this way round is read too, and comes round just the same.
            return (1..127).filter(|d: &u8| d.count_ones() > 1).find(|d| chosen(*d) == s).map(Chosen);
        };
        let Some(n) = m.get(1) else { return Some(Weekday) };
        let n = n.as_str().parse().ok()?;
        Some(match m.get(4) {
            Some(d) => Months(n, d.as_str().parse().ok()?),
            None if m.get(2).is_some() => Repeat::Days(n),
            None => Weeks(n),
        })
    }

    /// So many times in each week or month, if it has that many days.
    pub fn target(times: u32, span: Span) -> Option<Self> {
        let most = if span == Span::Week { 7 } else { 31 };
        (1..=most).contains(&times).then_some(Target(times, span))
    }

    pub fn words(&self) -> String {
        let each = |n: u32, u| if n == 1 { format!("every {u}") } else { format!("every {n} {u}s") };
        match *self {
            Repeat::Days(n) => each(n, "day"),
            Weeks(n) => each(n, "week"),
            Months(n, _) if n % 12 == 0 => each(n / 12, "year"),
            Months(n, _) => each(n, "month"),
            Weekday => "every weekday".into(),
            Chosen(d) => format!("every {}", chosen(d)),
            Target(1, s) => format!("once a {s}"),
            Target(n, s) => format!("{n} times a {s}"),
        }
    }

    fn step(&self, t: NaiveDateTime, k: i64) -> Option<NaiveDateTime> {
        let days = |n: u32| t.checked_add_signed(TimeDelta::try_days(k.checked_mul(n.into())?)?);
        match *self {
            Repeat::Days(n) => days(n),
            Weeks(n) => days(n * 7),
            Target(_, Span::Week) => days(7),
            Target(_, Span::Month) => Months(1, 31).step(t, k),
            Weekday | Chosen(_) => days(1),
            Months(n, day) => {
                let by = chrono::Months::new(k.unsigned_abs().checked_mul(n.into())?.try_into().ok()?);
                let first = t.with_day(1)?;
                let first = if k < 0 { first.checked_sub_months(by) } else { first.checked_add_months(by) }?;
                (1..=day).rev().find_map(|d| first.with_day(d))
            }
        }
    }

    /// Whether it can be on that day of the week.
    fn fits(&self, t: NaiveDateTime) -> bool {
        let on = match *self {
            Weekday => 0b11111,
            Chosen(d) => d,
            _ => return true,
        };
        on >> t.weekday().num_days_from_monday() & 1 == 1
    }

    /// When it is due again after being done. `slot` is when it was meant to be, if this one was moved: the rest
    /// keep to that. Ones that were missed are passed over.
    pub fn next(&self, due: Due, slot: Option<Due>, now: NaiveDateTime) -> Option<Due> {
        if let Target(_, span) = self {
            return Some(Due::day(span.next_end(now.date())));
        }
        let from = slot.unwrap_or(due);
        let after = from.at.max(due.at);
        (1..)
            .map_while(|k| self.step(from.at, k))
            .map(|at| Due { at, ..from })
            .find(|d| d.at > after && !d.late(now) && self.fits(d.at))
    }

    /// When it is due again after being done on that day, however long ago it was. Unlike `next`, never on that same day.
    pub fn after(&self, due: Due, slot: Option<Due>, day: NaiveDate) -> Option<Due> {
        let from = if let Target(..) = self { day } else { day.succ_opt()? };
        self.next(due, slot, from.and_time(NaiveTime::MIN))
    }

    /// The days it falls on, counted from `day` both ways: the last one up to `from`, and every one after that until the
    /// second after `to`.
    pub fn around(&self, day: NaiveDate, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        let on = |k| self.step(day.and_time(NaiveTime::MIN), k);
        let mut l = vec![];
        for d in (1..).map_while(|k: i64| on(-k)).filter(|t| self.fits(*t)).map(|t| t.date()) {
            l.push(d);
            if d <= from {
                break;
            }
        }
        l.reverse();
        for d in (0..).map_while(on).filter(|t| self.fits(*t)).map(|t| t.date()) {
            l.push(d);
            if l.len() > 1 && l[l.len() - 2] > to {
                break;
            }
        }
        let start = l.iter().rposition(|d| *d <= from).unwrap_or(0);
        l.split_off(start)
    }

    fn of(n: u32, unit: &str, d: Due, now: NaiveDateTime) -> Option<Plan> {
        let r = match unit {
            "day" => Repeat::Days(n),
            "week" => Weeks(n),
            "month" => Months(n, d.at.day()),
            "year" => Months(n * 12, d.at.day()),
            _ if n == 1 => Weekday,
            _ => return None,
        };
        if let Repeat::Days(n) | Weeks(n) | Months(n, _) = r {
            if !(1..=999).contains(&n) {
                return None;
            }
        }
        let due = if !r.fits(d.at) { r.next(d, None, now)? } else { d };
        Some(Plan::new("", Some(due), Some(r)))
    }

    /// The next 15th, for "every month on the 15th 9am".
    fn nth(day: &str, time: &str, n: u32, now: NaiveDateTime) -> Option<Plan> {
        let day = day.parse().ok().filter(|d| (1..=31).contains(d))?;
        let t = Due::typed(format!("today {time}").trim(), now)?;
        let r = Months(n, day);
        if !(1..=999).contains(&n) {
            return None;
        }
        let due = (0..=1)
            .filter_map(|k| Months(1, day).step(t.at, k))
            .map(|at| Due { at, ..t })
            .find(|d| !d.late(now))?;
        Some(Plan::new("", Some(due), Some(r)))
    }

    /// Several days, for "every mon, wed and fri 2pm" or "every tue to thu".
    fn some(names: &str, time: &str, now: NaiveDateTime) -> Option<Plan> {
        static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("{NAME}|to|-")).unwrap());
        let (mut days, mut last, mut range) = (0u8, 0, false);
        for w in WORD.find_iter(names).map(|m| m.as_str()) {
            if w == "to" || w == "-" {
                range = true;
                continue;
            }
            let d = WEEK.iter().position(|n| w.starts_with(n))?;
            while range && last != d {
                last = (last + 1) % 7;
                days |= 1 << last;
            }
            days |= 1 << d;
            (last, range) = (d, false);
        }
        let r = match days {
            0b11111 => Weekday,
            0b1111111 => Repeat::Days(1),
            d if d.count_ones() == 1 => Weeks(1),
            d => Chosen(d),
        };
        let t = Due::typed(format!("today {time}").trim(), now)?;
        let due = (0..=7)
            .filter_map(|k| {
                Some(Due {
                    at: t.at.checked_add_days(chrono::Days::new(k))?,
                    ..t
                })
            })
            .find(|d| !d.late(now) && Chosen(days).fits(d.at))?;
        Some(Plan::new("", Some(due), Some(r)))
    }

    /// Reads what follows "every". `front` is when it starts, if that came first, as in "fri 3pm every week".
    fn typed(s: &str, now: NaiveDateTime, front: Option<Due>) -> Option<Plan> {
        fn whole(s: &str) -> Regex {
            Regex::new(&format!("^(?:{s})$")).unwrap()
        }
        static UNITS: LazyLock<Regex> = LazyLock::new(|| whole("(?:([0-9]{1,3})(?:nd|rd|th)? |(other|second) )?(weekday|day|week|month|year)s?(?: (.+))?"));
        static DAYS: LazyLock<Regex> = LazyLock::new(|| whole("(?:(other|second|2nd) )?((?:mon|tue|wed|thu|fri|sat|sun)[a-z]*(?: .+)?)"));
        static NTH: LazyLock<Regex> = LazyLock::new(|| whole("(?:on )?(?:the )?([0-9]{1,2})(?:st|nd|rd|th)(?: (.+))?"));
        static DATE: LazyLock<Regex> = LazyLock::new(|| whole("(?:[0-9]{1,2}(?:st|nd|rd|th)? )?(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec).*"));
        static SOME: LazyLock<Regex> = LazyLock::new(|| whole(&format!("({NAME}(?:(?: ?, ?and | ?, ?| ?& ?| and | to | ?- ?| ){NAME})+)(?: (.+))?")));
        let q = s.trim().to_lowercase();
        let nth = |s: &str, n| NTH.captures(s).and_then(|m| Repeat::nth(&m[1], m.get(2).map_or("", |g| g.as_str()), n, now));
        if let Some(m) = UNITS.captures(&q) {
            let n = if m.get(2).is_some() {
                2
            } else {
                m.get(1).map_or(Some(1), |n| n.as_str().parse().ok())?
            };
            let unit = &m[3];
            let Some(rest) = m.get(4).map(|r| r.as_str()) else {
                return Repeat::of(n, unit, front.unwrap_or(Due::day(now.date())), now);
            };
            if front.is_some() {
                return None;
            }
            if unit == "month" {
                if let Some(p) = nth(rest, n) {
                    return Some(p);
                }
            }
            return Repeat::of(n, unit, Due::typed(rest, now)?, now);
        }
        if front.is_some() {
            return None;
        }
        if let Some(m) = SOME.captures(&q) {
            return Repeat::some(&m[1], m.get(2).map_or("", |g| g.as_str()), now);
        }
        if let Some(m) = DAYS.captures(&q) {
            return Repeat::of(if m.get(1).is_some() { 2 } else { 1 }, "week", Due::typed(&m[2], now)?, now);
        }
        if DATE.is_match(&q) {
            return Repeat::of(1, "year", Due::typed(&q, now)?, now);
        }
        nth(&q, 1)
    }
}

/// What was typed for a task: its words, when it is due, and how often.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub text: String,
    pub due: Option<Due>,
    pub repeat: Option<Repeat>,
}

impl Plan {
    fn new(text: &str, due: Option<Due>, repeat: Option<Repeat>) -> Self {
        Plan {
            text: text.into(),
            due,
            repeat,
        }
    }

    /// Splits "gym, 5 times a week". None without a target at the end.
    fn targeted(s: &str, now: NaiveDateTime) -> Option<Self> {
        const TIMES: [&str; 11] = ["", "once", "twice", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
        static FORM: LazyLock<Regex> = LazyLock::new(|| {
            let count = format!("(once|twice)|([0-9]{{1,2}}|{}) ?(?:times?|days?|x)", TIMES[3..].join("|"));
            Regex::new(&format!(
                "(?i)^(.+?),? (?:(?:with )?(?:a )?target (?:of )?)?(?:{count})(?: in)?(?: an? | per | each | every | ?/ ?)(week|month)$"
            ))
            .unwrap()
        });
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        let m = FORM.captures(&s)?;
        let times = m.get(2).or(m.get(3))?.as_str().to_lowercase();
        let times = times.parse().ok().or_else(|| TIMES.iter().position(|t| *t == times).map(|n| n as u32))?;
        let span = if m[4].eq_ignore_ascii_case("week") { Span::Week } else { Span::Month };
        Some(Plan::new(&m[1], Some(Due::day(span.end(now.date()))), Some(Repeat::target(times, span)?)))
    }

    /// Splits "timesheet every fri 3pm". The timing has to come last, and anything unclear stays in the task.
    pub fn split(s: &str, now: NaiveDateTime) -> Self {
        if let Some(p) = Plan::targeted(s, now) {
            return p;
        }
        let w: Vec<&str> = s.split_whitespace().collect();
        if let Some(i) = w.iter().rposition(|w| w.eq_ignore_ascii_case("every")) {
            let end = w[i + 1..].join(" ");
            if i == 0 {
                if Repeat::typed(&end, now, None).is_some() {
                    return Plan::new(s, None, None);
                }
            } else {
                let mut words = &w[..i];
                if i > 1 && words[i - 1].eq_ignore_ascii_case("due") {
                    words = &words[..i - 1];
                }
                let words = words.join(" ");
                let (text, d) = Due::split(&words, now);
                if let Some(p) = d.and_then(|d| Repeat::typed(&end, now, Some(d))) {
                    return Plan { text, ..p };
                }
                if let Some(p) = Repeat::typed(&end, now, None) {
                    return Plan { text: words, ..p };
                }
            }
        }
        let (text, due) = Due::split(s, now);
        Plan { text, due, repeat: None }
    }

    /// Reads a timing that is all of the text.
    pub fn typed(s: &str, now: NaiveDateTime) -> Option<Self> {
        if let Some(p) = Plan::targeted(&format!("x {s}"), now).filter(|p| p.text == "x") {
            return Some(p);
        }
        if s.split_whitespace().any(|w| w.eq_ignore_ascii_case("every")) {
            return Some(Plan::split(&format!("x {s}"), now)).filter(|p| p.text == "x" && p.repeat.is_some());
        }
        Due::typed(s, now).map(|d| Plan::new("", Some(d), None))
    }

    pub fn words(&self, now: NaiveDateTime) -> String {
        if let Some(r @ Target(..)) = self.repeat {
            return r.words();
        }
        let l: Vec<String> = [self.repeat.map(|r| r.words()), self.due.map(|d| d.words(now))].into_iter().flatten().collect();
        l.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Friday.
    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 25).unwrap().and_hms_opt(10, 0, 0).unwrap()
    }

    #[test]
    fn at_the_end_of_a_task() {
        let s = |q: &str| {
            let p = Plan::split(q, now());
            let d = p.due.map_or(String::new(), |d| d.to_string());
            format!("{}|{d}|{}", p.text, p.repeat.map_or(String::new(), |r| r.to_string()))
        };
        for (q, want) in [
            ("timesheet every fri 3pm", "timesheet|2026-12-25T15:00|1 week"),
            ("timesheet every friday at 9am", "timesheet|2027-01-01T09:00|1 week"),
            ("timesheet fri 3pm every week", "timesheet|2026-12-25T15:00|1 week"),
            ("bins every other mon", "bins|2026-12-28|2 week"),
            ("bins every 2 weeks tue 7am", "bins|2026-12-29T07:00|2 week"),
            ("tablets every day 8am", "tablets|2026-12-26T08:00|1 day"),
            ("sweep every day", "sweep|2026-12-25|1 day"),
            ("prestart every weekday 6:30am", "prestart|2026-12-28T06:30|weekday"),
            ("rent every month on the 1st", "rent|2027-01-01|1 month 1"),
            ("bas every 3 months 28 jan", "bas|2027-01-28|3 month 28"),
            ("invoice every 31st 5pm", "invoice|2026-12-31T17:00|1 month 31"),
            ("rego every 4 mar", "rego|2027-03-04|12 month 4"),
            ("rego due 4 mar every year", "rego|2027-03-04|12 month 4"),
            ("Grease press due every 2 months", "Grease press|2026-12-25|2 month 25"),
            ("order plate fri 2pm", "order plate|2026-12-25T14:00|"),
            ("gym every mon wed fri 2pm", "gym|2026-12-25T14:00|mon wed fri"),
            ("gym every Mon, Wed and Fri at 9am", "gym|2026-12-28T09:00|mon wed fri"),
            ("bins every tuesday & thursday", "bins|2026-12-29|tue thu"),
            ("toolbox every mon to thu 7am", "toolbox|2026-12-28T07:00|mon tue wed thu"),
            ("prestart every mon-fri", "prestart|2026-12-25|weekday"),
            ("x every sat to mon", "x|2026-12-26|mon sat sun"),
            ("x every mon mon", "x|2026-12-28|1 week"),
            ("x every fri mon", "x|2026-12-25|mon fri"),
            ("x every mon to sun", "x|2026-12-25|1 day"),
            ("order plate 12 jan", "order plate|2027-01-12|"),
            ("ring Sample tomorrow", "ring Sample|2026-12-26|"),
            ("pay due 4/3", "pay|2027-03-04|"),
            ("call at 3:30pm", "call|2026-12-25T15:30|"),
            ("gym, 5 times a week", "gym|2026-12-27|1 week"),
            ("call home twice a month", "call home|2026-12-31|1 month 31"),
        ] {
            assert_eq!(s(q), want, "{q}");
        }
        for q in [
            "check every weld",
            "check every mon wed weld",
            "every fri 3pm",
            "test every 3 beams",
            "bolt every 300",
            "read every 0 days",
            "look at every",
            "order 3/4 plate",
            "fit bolts 3/4",
            "rod 6.30",
            "order 6 mm plate",
            "monday",
            "fri 2pm meeting notes",
            "x every 0 months on the 1st",
            "gym 8 times a week",
            "gym 0 times a week",
            "run 32 times a month",
            "pay 5 a week",
            "3 times a week",
            "gym 5 times",
            "look 5 times a day",
        ] {
            assert_eq!(s(q), format!("{q}||"));
        }
    }

    #[test]
    fn targets() {
        for (q, want) in [
            ("gym, 5 times a week", "gym, 5 times a week"),
            ("gym 5x a week", "gym, 5 times a week"),
            ("gym 5x/week", "gym, 5 times a week"),
            ("Gym with a target of 5 times in a week", "Gym, 5 times a week"),
            ("gym five days per week", "gym, 5 times a week"),
            ("gym 5 times every week", "gym, 5 times a week"),
            ("call  home twice a month", "call home, 2 times a month"),
            ("sauna once a week", "sauna, once a week"),
            ("read 31 times a month", "read, 31 times a month"),
        ] {
            let p = Plan::split(q, now());
            assert_eq!(format!("{}, {}", p.text, p.words(now())), want, "{q}");
        }
        let p = Plan::typed("3 times a week", now()).unwrap();
        assert_eq!((p.due.unwrap().to_string().as_str(), p.repeat), ("2026-12-27", Some(Target(3, Span::Week))));
        assert_eq!(Plan::typed("gym 3 times a week", now()), None);
    }

    #[test]
    fn words() {
        assert_eq!(Plan::split("a every fri 3pm", now()).words(now()), "every week, due today 15:00");
        assert_eq!(Months(24, 1).words(), "every 2 years");
        assert_eq!(Repeat::read("mon wed").unwrap().words(), "every mon wed");
        assert_eq!(Plan::typed("every thing", now()), None);
        assert_eq!(Plan::typed("fri 2pm every week", now()).unwrap().repeat, Some(Weeks(1)));
        let w = |s| Due::read(s).unwrap().words(now());
        assert_eq!(w("2026-12-25"), "due today");
        assert_eq!(w("2026-12-24T09:00"), "overdue, yesterday 09:00");
        assert_eq!(w("2027-01-12"), "due tue 12 jan 2027");
        for bad in ["soon", "2027-02-30", "2027-01-05T14:00:00Z", "2027-02-30T10:00", "2027-1-5", "15"] {
            assert_eq!(Due::read(bad), None, "{bad}");
        }
        for bad in [
            "0 day",
            "01 day",
            "1000 day",
            "1 month",
            "1 month 32",
            "1 year",
            "Weekday",
            "wed mon",
            "mon mon",
            "mon",
            "mon  wed",
            "mon tue wed thu fri sat sun",
            "mon,wed",
        ] {
            assert_eq!(Repeat::read(bad), None, "{bad}");
        }
    }
}
