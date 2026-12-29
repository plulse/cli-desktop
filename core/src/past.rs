//! Which day before today was meant, for marking off what was forgotten.
use chrono::{Datelike, NaiveDate, TimeDelta};
use regex::Regex;
use std::sync::LazyLock;

/// Splits "gym fri" into its words and the last Friday before today. Without a day at the end that is None.
pub fn split(s: &str, today: NaiveDate) -> (String, Option<NaiveDate>) {
    static DAY: LazyLock<Regex> = LazyLock::new(|| {
        let names = "(mon|tues?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:day)?";
        Regex::new(&format!(
            r"(?i)^(?:(.*?\S) )?(?:(?:on|last) )?(today|yesterday|([0-9]{{1,2}}) days? ago|{names})$"
        ))
        .unwrap()
    });
    const WEEK: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some(m) = DAY.captures(&t) else { return (t, None) };
    let said = m[2].to_lowercase();
    let back = if let Some(n) = m.get(3) {
        n.as_str().parse().ok()
    } else if said == "today" {
        Some(0)
    } else if said == "yesterday" {
        Some(1)
    } else {
        let on = WEEK.iter().position(|d| said.starts_with(d));
        on.map(|on| (i64::from(today.weekday().num_days_from_monday()) - 1 - on as i64).rem_euclid(7) + 1)
    };
    let Some(back) = back else { return (t, None) };
    let what = m.get(1).map_or("", |w| w.as_str());
    (what.strip_suffix(',').unwrap_or(what).into(), Some(today - TimeDelta::days(back)))
}

/// "yesterday", or "fri 25 dec"
pub fn words(d: NaiveDate, today: NaiveDate) -> String {
    match (today - d).num_days() {
        0 => "today".into(),
        1 => "yesterday".into(),
        _ => d.format("%a %-d %b").to_string().to_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_day() {
        let fri = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        for (q, want) in [
            ("gym yesterday", "gym|2026-12-24"),
            ("gym on Wed", "gym|2026-12-23"),
            ("gym last friday", "gym|2026-12-18"),
            ("gym sat", "gym|2026-12-19"),
            ("gym 3 days ago", "gym|2026-12-22"),
            ("ring  Sample today", "ring Sample|2026-12-25"),
            ("gym, thursday", "gym|2026-12-24"),
            ("yesterday", "|2026-12-24"),
            ("mon", "|2026-12-21"),
            ("gym", "gym|"),
            ("order monitor", "order monitor|"),
            ("", "|"),
        ] {
            let (what, day) = split(q, fri);
            assert_eq!(format!("{what}|{}", day.map_or(String::new(), |d| d.to_string())), want, "{q}");
        }
        assert_eq!(words(fri - TimeDelta::days(1), fri), "yesterday");
        assert_eq!(words(fri - TimeDelta::days(7), fri), "fri 18 dec");
    }
}
