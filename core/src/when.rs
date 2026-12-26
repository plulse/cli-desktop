//! Reads times such as "3pm" and appointments such as "fri 2pm site meeting". The rules are the launcher's,
//! and days come before months, as in Australia.
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use regex::{Captures, Regex};
use std::sync::LazyLock;

fn whole(s: &str) -> Regex {
    Regex::new(&format!("(?i)^(?:{s})$")).unwrap()
}
fn part<'a>(m: &Captures<'a>, i: usize) -> &'a str {
    m.get(i).map_or("", |g| g.as_str())
}
fn one_space(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn time(h: &str, m: &str, half: &str) -> Option<NaiveTime> {
    let mut h: u32 = h.parse().ok()?;
    if !half.is_empty() {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + if half.eq_ignore_ascii_case("pm") { 12 } else { 0 };
    }
    NaiveTime::from_hms_opt(h, m.parse().unwrap_or(0), 0)
}

/// Reads "3pm", "6:30", "tomorrow 9am" and "20m" (from now), and gives back whatever follows it.
/// A bare "6" could mean morning or evening, so it is not a time.
pub fn read_time(q: &str, now: NaiveDateTime) -> Option<(NaiveDateTime, String)> {
    static SPAN: LazyLock<Regex> = LazyLock::new(|| Regex::new("^(?:in )?([0-9]{1,4}) ?(minutes|mins|min|m|hours|hour|hrs|hr|h)(?: (.*))?$").unwrap());
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| whole("(?:at )?([0-9]{1,2})(?:[:.]([0-9]{2}))? ?(am|pm)?(?: (.*))?"));
    let s = one_space(q);
    if let Some(m) = SPAN.captures(&s) {
        let n: i64 = part(&m, 1).parse().ok().filter(|n| *n > 0)?;
        let d = if part(&m, 2).starts_with('h') {
            TimeDelta::hours(n)
        } else {
            TimeDelta::minutes(n)
        };
        return Some((now + d, part(&m, 3).into()));
    }
    let after = s.get(..9).filter(|w| w.eq_ignore_ascii_case("tomorrow ")).map(|_| &s[9..]);
    let m = CLOCK.captures(after.unwrap_or(&s))?;
    if part(&m, 2).is_empty() && part(&m, 3).is_empty() {
        return None;
    }
    let t = now.date().and_time(time(part(&m, 1), part(&m, 2), part(&m, 3))?);
    let t = if after.is_some() || t <= now { t + Days::new(1) } else { t };
    Some((t, part(&m, 4).into()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub start: NaiveDateTime,
    /// None for the whole day.
    pub end: Option<NaiveDateTime>,
    pub what: String,
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// None if the day or time can't be read for certain, or nothing says what it is.
pub fn read(q: &str, now: NaiveDateTime) -> Option<Slot> {
    const MONTH: &str =
        "(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)";
    const YEAR: &str = "(?: (20[0-9]{2}))?";
    const CLOCK: &str = "([0-9]{1,2})(?:[:.]([0-9]{2}))? ?(am|pm)?";
    fn head(s: &str) -> Regex {
        whole(&format!("(?:on )?{s}(?: (.*))?"))
    }
    static WORD: LazyLock<Regex> = LazyLock::new(|| head("(today|tomorrow)"));
    static WEEK: LazyLock<Regex> =
        LazyLock::new(|| head("(mon(?:day)?|tue(?:s(?:day)?)?|wed(?:nesday)?|thu(?:r(?:s(?:day)?)?)?|fri(?:day)?|sat(?:urday)?|sun(?:day)?)"));
    static DAY_MONTH: LazyLock<Regex> = LazyLock::new(|| head(&format!("([0-9]{{1,2}})(?:st|nd|rd|th)? {MONTH}{YEAR}")));
    static MONTH_DAY: LazyLock<Regex> = LazyLock::new(|| head(&format!("{MONTH} ([0-9]{{1,2}})(?:st|nd|rd|th)?{YEAR}")));
    static SLASHES: LazyLock<Regex> = LazyLock::new(|| head("([0-9]{1,2})/([0-9]{1,2})(?:/([0-9]{4}|[0-9]{2}))?"));
    static TIMES: LazyLock<Regex> = LazyLock::new(|| whole(&format!("(?:at )?{CLOCK}(?: ?(?:-|to|until) ?{CLOCK})?(?: (.*))?")));
    static LIKE_TIME: LazyLock<Regex> = LazyLock::new(|| whole("[0-9]{1,2}[:.][0-9]{2}.*"));

    let s = one_space(q);
    let today = now.date();
    // Without a year it is the next time that date comes round, which for 29 February can be a few years off.
    let on = |d: &str, m: u32, y: &str| {
        let d: u32 = d.parse().ok()?;
        match y.parse::<i32>() {
            Ok(y) => NaiveDate::from_ymd_opt(if y < 100 { 2000 + y } else { y }, m, d),
            Err(_) => (0..=8).find_map(|n| NaiveDate::from_ymd_opt(today.year() + n, m, d).filter(|d| *d >= today)),
        }
    };
    let month = |w: &str| MONTHS.iter().position(|m| w[..3].eq_ignore_ascii_case(m)).map(|i| i as u32 + 1);

    let (mut day, mut rest, mut weekday) = (None, s.as_str(), false);
    if let Some(m) = WORD.captures(&s) {
        day = Some(if part(&m, 1).eq_ignore_ascii_case("today") {
            today
        } else {
            today + Days::new(1)
        });
        rest = part(&m, 2);
    } else if let Some(m) = WEEK.captures(&s) {
        let d = DAYS.iter().position(|d| part(&m, 1)[..3].eq_ignore_ascii_case(d))? as u64;
        day = Some(today + Days::new((d + 7 - u64::from(today.weekday().num_days_from_monday())) % 7));
        weekday = true;
        rest = part(&m, 2);
    } else if let Some(m) = DAY_MONTH.captures(&s) {
        day = Some(on(part(&m, 1), month(part(&m, 2))?, part(&m, 3))?);
        rest = part(&m, 4);
    } else if let Some(m) = MONTH_DAY.captures(&s) {
        day = Some(on(part(&m, 2), month(part(&m, 1))?, part(&m, 3))?);
        rest = part(&m, 4);
    } else if let Some(m) = SLASHES.captures(&s) {
        day = Some(on(part(&m, 1), part(&m, 2).parse().ok()?, part(&m, 3))?);
        rest = part(&m, 4);
    }
    // A number is only a time if it says so: "fri 3 beams to site" is about three beams.
    let t = TIMES.captures(rest).filter(|m| [2, 3, 6].iter().any(|i| !part(m, *i).is_empty()));
    let Some(m) = t else {
        let d = day?;
        if rest.trim().is_empty() || LIKE_TIME.is_match(rest) {
            return None;
        }
        let d = if weekday && d == today { d + Days::new(7) } else { d };
        return Some(Slot {
            start: d.and_time(NaiveTime::MIN),
            end: None,
            what: rest.into(),
        });
    };
    let what = part(&m, 7);
    if what.trim().is_empty() {
        return None;
    }
    let b = if part(&m, 4).is_empty() {
        None
    } else {
        Some(time(part(&m, 4), part(&m, 5), part(&m, 6))?)
    };
    // In "2-4pm" the start takes the pm from the end, unless that would put it after, as in "11-1pm".
    let a = if part(&m, 3).is_empty() && !part(&m, 6).is_empty() {
        time(part(&m, 1), part(&m, 2), part(&m, 6))
            .filter(|a| b.is_some_and(|b| *a < b))
            .or_else(|| time(part(&m, 1), part(&m, 2), "am"))?
    } else {
        time(part(&m, 1), part(&m, 2), part(&m, 3))?
    };
    let mut start = day.unwrap_or(today).and_time(a);
    if start <= now {
        start = match day {
            None => start + Days::new(1),
            Some(_) if weekday => start + Days::new(7),
            _ => start,
        };
    }
    let mut end = b.map_or(start + TimeDelta::hours(1), |b| start.date().and_time(b));
    if end <= start {
        end = end + Days::new(1);
    }
    Some(Slot {
        start,
        end: Some(end),
        what: what.into(),
    })
}

/// An appointment as a calendar file, for the user's own calendar program to open and save.
/// Times have no zone, so 2pm stays 2pm.
pub fn calendar(s: &Slot, id: &str, stamp: &str) -> String {
    let text = s.what.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n");
    let when = match s.end {
        Some(e) => format!("DTSTART:{}\r\nDTEND:{}", s.start.format("%Y%m%dT%H%M%S"), e.format("%Y%m%dT%H%M%S")),
        None => format!(
            "DTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{}",
            s.start.format("%Y%m%d"),
            (s.start + Days::new(1)).format("%Y%m%d")
        ),
    };
    // Lines can be no longer than 75 bytes, and go on after a line break and a space.
    let (mut title, mut wide) = (String::new(), 0);
    for c in format!("SUMMARY:{text}").chars() {
        if wide + c.len_utf8() > 73 {
            title.push_str("\r\n ");
            wide = 1;
        }
        title.push(c);
        wide += c.len_utf8();
    }
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//CLI Desktop//EN\r\nBEGIN:VEVENT\r\nUID:{id}\r\nDTSTAMP:{stamp}\r\n{when}\r\n{title}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Friday morning.
    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 25).unwrap().and_hms_opt(10, 0, 0).unwrap()
    }
    fn show(q: &str) -> String {
        let f = |t: NaiveDateTime| t.format("%Y-%m-%dT%H:%M").to_string();
        read(q, now()).map_or("none".into(), |s| format!("{} {} {}", f(s.start), s.end.map_or("null".into(), f), s.what))
    }

    #[test]
    fn appointments() {
        for (q, want) in [
            ("fri 2pm site meeting", "2026-12-25T14:00 2026-12-25T15:00 site meeting"),
            ("Friday 9am early", "2027-01-01T09:00 2027-01-01T10:00 early"),
            ("mon 9:30 crane", "2026-12-28T09:30 2026-12-28T10:30 crane"),
            ("tomorrow 9am-11am audit", "2026-12-26T09:00 2026-12-26T11:00 audit"),
            ("12 jan 2-4pm review", "2027-01-12T14:00 2027-01-12T16:00 review"),
            ("on 3rd March 2027 at 8am to 10:30am pour", "2027-03-03T08:00 2027-03-03T10:30 pour"),
            ("jan 5 11-1pm lunch", "2027-01-05T11:00 2027-01-05T13:00 lunch"),
            ("tue 10pm-2am shutdown", "2026-12-29T22:00 2026-12-30T02:00 shutdown"),
            ("4/2 7am delivery", "2027-02-04T07:00 2027-02-04T08:00 delivery"),
            ("31/12/26 5pm drinks", "2026-12-31T17:00 2026-12-31T18:00 drinks"),
            ("3pm call Sample", "2026-12-25T15:00 2026-12-25T16:00 call Sample"),
            ("9am call Sample", "2026-12-26T09:00 2026-12-26T10:00 call Sample"),
            ("tomorrow stocktake", "2026-12-26T00:00 null stocktake"),
            ("12 jan 2400 plate delivery", "2027-01-12T00:00 null 2400 plate delivery"),
            ("mon 3 beams to site", "2026-12-28T00:00 null 3 beams to site"),
            ("29 feb leap", "2028-02-29T00:00 null leap"),
        ] {
            assert_eq!(show(q), want, "{q}");
        }
        for bad in [
            "site meeting",
            "fri",
            "fri 2pm",
            "31 feb 2pm x",
            "13/13 x",
            "fri 25:00 x",
            "fri 13pm x",
            "",
            "é",
            "tomorrow",
        ] {
            assert_eq!(show(bad), "none", "{bad}");
        }
    }

    #[test]
    fn times() {
        let r = |q| read_time(q, now()).map(|(t, w)| format!("{}|{w}", t.format("%d %H:%M")));
        for (q, want) in [
            ("3pm ring", "25 15:00|ring"),
            ("9am ring", "26 09:00|ring"),
            ("tomorrow 11am x", "26 11:00|x"),
            ("20m tea", "25 10:20|tea"),
            ("in 2 hours tea", "25 12:00|tea"),
            ("6:30", "26 06:30|"),
        ] {
            assert_eq!(r(q).as_deref(), Some(want), "{q}");
        }
        for bad in ["6 eggs", "0m x", "25:00 x", "13pm x", "soon", ""] {
            assert_eq!(r(bad), None, "{bad}");
        }
    }

    #[test]
    fn calendar_files() {
        let s = calendar(&read("12 jan 2pm-4pm bolts, nuts; more", now()).unwrap(), "a", "b");
        assert!(s.contains("DTSTART:20270112T140000\r\nDTEND:20270112T160000\r\nSUMMARY:bolts\\, nuts\\; more\r\n"));
        let long = "é".repeat(100);
        let s = calendar(&read(&format!("12 jan {long}"), now()).unwrap(), "a", "b");
        assert!(s.contains("DTSTART;VALUE=DATE:20270112\r\nDTEND;VALUE=DATE:20270113\r\n"));
        assert!(s.split("\r\n").all(|l| l.len() <= 75) && s.replace("\r\n ", "").contains(&long));
    }
}
