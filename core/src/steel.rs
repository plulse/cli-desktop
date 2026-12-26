//! What steel sections weigh, and sizes for bolts, with the launcher's tables and wording. answers/ has the rules, the
//! cases and where the numbers come from.
use crate::calc::rounded;
use crate::units::{figures, tidy};
use regex::Regex;
use std::f64::consts::PI;
use std::sync::LazyLock;

/// The name says what a metre weighs.
const UB: &str = "610 125 113 101, 530 92.4 82.0, 460 82.1 74.6 67.1, 410 59.7 53.7, 360 56.7 50.7 44.7, 310 46.2 40.4 32.0, \
    250 37.3 31.4 25.7, 200 29.8 25.4 22.3 18.2, 180 22.2 18.1 16.1, 150 18.0 14.0";
const UC: &str = "310 158 137 118 96.8, 250 89.5 72.9, 200 59.5 52.2 46.2, 150 37.2 30.0 23.4, 100 14.8";
const PFC: &str = "380 55.2, 300 40.1, 250 35.5, 230 25.1, 200 22.9, 180 20.9, 150 17.7, 125 11.9, 100 8.33, 75 5.92";
/// Many are rolled thinner than their name says, so their sizes alone would give too much.
const ANGLES: &str = "200x200x26 76.8, 200x200x20 60.1, 200x200x18 54.4, 200x200x16 48.7, 200x200x13 40.0, \
    150x150x19 42.1, 150x150x16 35.4, 150x150x12 27.3, 150x150x10 21.9, 125x125x16 29.1, 125x125x12 22.5, 125x125x10 18.0, 125x125x8 14.9, \
    100x100x12 17.7, 100x100x10 14.2, 100x100x8 11.8, 100x100x6 9.16, 90x90x10 12.7, 90x90x8 10.6, 90x90x6 8.22, \
    75x75x10 10.5, 75x75x8 8.73, 75x75x6 6.81, 75x75x5 5.27, 65x65x10 9.02, 65x65x8 7.51, 65x65x6 5.87, 65x65x5 4.56, 55x55x6 4.93, 55x55x5 3.84, \
    50x50x8 5.68, 50x50x6 4.46, 50x50x5 3.48, 50x50x3 2.31, 40x40x6 3.50, 40x40x5 2.73, 40x40x3 1.83, 30x30x6 2.56, 30x30x5 2.01, 30x30x3 1.35, \
    25x25x6 2.08, 25x25x5 1.65, 25x25x3 1.12, \
    150x100x12 22.5, 150x100x10 18.0, 150x90x16 27.9, 150x90x12 21.6, 150x90x10 17.3, 150x90x8 14.3, \
    125x75x12 17.7, 125x75x10 14.2, 125x75x8 11.8, 125x75x6 9.16, 100x75x10 12.4, 100x75x8 10.3, 100x75x6 7.98, \
    75x50x8 7.23, 75x50x6 5.66, 75x50x5 4.40, 65x50x8 6.59, 65x50x6 5.16, 65x50x5 4.02";

/// Kilograms in a square millimetre a metre long.
const STEEL: f64 = 0.00785;

/// The first word of each entry in a table, and the rest of them.
fn table(s: &'static str) -> impl Iterator<Item = (&'static str, Vec<&'static str>)> {
    s.split(", ").map(|e| {
        let mut w = e.split(' ');
        (w.next().unwrap_or(""), w.collect())
    })
}

fn sizes(s: &'static str) -> String {
    table(s).map(|e| e.0).collect::<Vec<_>>().join(", ")
}

/// What a metre weighs, and anything to say about that.
struct Section {
    name: String,
    metre: f64,
    note: &'static str,
}

/// "310ub40.4 6m", "100x50x3 rhs 6m x4" or "75x75x6 ea". None if this is not about a section.
pub fn weigh(q: &str) -> Option<String> {
    const N: &str = r"[0-9]+(?:\.[0-9]+)?";
    const KIND: &str = "shs|rhs|chs|pipe|flat|angle|ea|ua";
    static LONG: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"({N}) (mm|m)\b")).unwrap());
    static NAMED: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^([0-9]+) ?(ub|uc|pfc)(?: ?({N}))?((?: .+)?)$")).unwrap());
    static SIZED: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^(?:({KIND}) )?({N}(?: ?[x*] ?{N}){{1,2}})(?: ?({KIND}))?((?: .+)?)$")).unwrap());
    let s = q.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let s = LONG.replace_all(&s, "$1$2");
    if let Some(m) = NAMED.captures(&s) {
        return named(&m[1], &m[2], m.get(3).map(|g| g.as_str()), &m[4]);
    }
    let m = SIZED.captures(&s)?;
    let kind = match (m.get(1), m.get(3)) {
        (Some(k), None) | (None, Some(k)) => k.as_str(),
        _ => return None,
    };
    let d: Vec<f64> = m[2].split(['x', '*']).filter_map(|n| n.trim().parse().ok()).collect();
    total(&made(kind, &d)?, &m[4])
}

fn named(size: &str, kind: &str, mass: Option<&str>, rest: &str) -> Option<String> {
    let k = kind.to_uppercase();
    let all = match kind {
        "ub" => UB,
        "uc" => UC,
        _ => PFC,
    };
    if kind == "pfc" && mass.is_some() {
        return None;
    }
    let Some((_, l)) = table(all).find(|e| e.0 == size) else {
        return Some(format!("There is no {size}{k}. They are {}", sizes(all)));
    };
    let section = |name: String, kg: &str| {
        let metre = kg.parse().ok()?;
        total(&Section { name, metre, note: "" }, rest)
    };
    if kind == "pfc" {
        return section(format!("{size}PFC"), l[0]);
    }
    let comes = format!("{size}{k} comes in {} kg/m", l.join(", "));
    let Some(mass) = mass else { return Some(comes) };
    let exact = l.iter().find(|m| m.parse::<f64>() == mass.parse());
    // 310UB40 is a common way to say 310UB40.4.
    let mut near = l.iter().filter(|m| m.parse().is_ok_and(|m| rounded(m, 0) == mass));
    match exact.or(near.next().filter(|_| near.next().is_none())) {
        Some(m) => section(format!("{size}{k}{m}"), m),
        None => Some(format!("There is no {size}{k}{mass}. {comes}")),
    }
}

/// One that goes by its sizes.
fn made(kind: &str, d: &[f64]) -> Option<Section> {
    let t = *d.last()?;
    let two = matches!(kind, "chs" | "pipe" | "flat");
    if t <= 0.0 || d.len() != if two { 2 } else { 3 } || d.iter().any(|n| *n > 1e6) {
        return None;
    }
    let name = |l: &[f64], k: &str| format!("{} {k}", l.iter().map(|n| figures(*n, 8)).collect::<Vec<_>>().join("x"));
    // Three figures, as the makers' tables have it.
    let three = |v: f64| figures(v, 3).parse::<f64>().ok();
    let section = |name, metre, note| Some(Section { name, metre, note });
    if kind == "flat" {
        return section(name(d, "flat"), d[0] * t * STEEL, "");
    }
    if two {
        return (t * 2.0 < d[0])
            .then_some(())
            .and_then(|()| section(name(d, "CHS"), three(PI * (d[0] - t) * t * STEEL)?, ""));
    }
    let (a, b) = (d[0].max(d[1]), d[0].min(d[1]));
    if matches!(kind, "shs" | "rhs") {
        // The corners are round: twice the thickness outside, or 2.5 times over 3 mm.
        let out = t * if t > 3.0 { 2.5 } else { 2.0 };
        if kind == "shs" && a != b || out * 2.0 > b {
            return None;
        }
        let area = 2.0 * t * (a + b - 2.0 * t) - (4.0 - PI) * (out * out - (out - t) * (out - t));
        return section(name(&[a, b, t], if a == b { "SHS" } else { "RHS" }), three(area * STEEL)?, "");
    }
    if t >= b || kind == "ea" && a != b || kind == "ua" && a == b {
        return None;
    }
    let name = name(&[a, b, t], if a == b { "EA" } else { "UA" });
    let listed = table(ANGLES).find(|e| name.split(' ').next() == Some(e.0));
    match listed {
        Some((_, kg)) => section(name, kg[0].parse().ok()?, ""),
        None => section(name, three(t * (a + b - t) * STEEL)?, ", not a listed size"),
    }
}

/// With a length such as 6m or 6000mm, and how many, in either order.
fn total(s: &Section, rest: &str) -> Option<String> {
    let (mut long, mut count) = (None, None);
    for w in rest.split_whitespace() {
        let metres = w.strip_suffix("mm").map(|n| (n, 0.001)).or(w.strip_suffix('m').map(|n| (n, 1.0)));
        if let Some((n, unit)) = metres {
            let plain =
                n.starts_with(|c: char| c.is_ascii_digit()) && n.ends_with(|c: char| c.is_ascii_digit()) && n.bytes().all(|b| b.is_ascii_digit() || b == b'.');
            let n = n.parse().ok().filter(|n: &f64| plain && *n > 0.0 && *n < 1e9)?;
            if long.replace(n * unit).is_some() {
                return None;
            }
        } else {
            let n = w.strip_prefix('x').unwrap_or(w).parse().ok().filter(|n: &i32| *n > 0)?;
            if count.replace(n).is_some() {
                return None;
            }
        }
    }
    let (name, note, each) = (&s.name, s.note, format!("{} kg/m", tidy(s.metre)));
    let Some(long) = long else {
        return count.is_none().then(|| format!("{each} ({name}{note})"));
    };
    let one = s.metre * long;
    let many = match count {
        Some(n) if n > 1 => format!(" each, {} kg for {n}", tidy(one * f64::from(n))),
        _ => String::new(),
    };
    Some(format!("{} kg{many} ({name}, {each}{note})", tidy(one)))
}

/// Each metric thread in millimetres: size, pitch, tapping drill, spanner, spanner of the older standard, spanner of a
/// high-strength structural bolt, clearance hole, then a drill for each fine pitch. "-" where there is none.
const THREADS: &str = "3 0.5 2.5 5.5 - - 3.4, 4 0.7 3.3 7 - - 4.5, 5 0.8 4.2 8 - - 5.5, 6 1 5 10 - - 6.6, 8 1.25 6.8 13 - - 9 1=7, \
    10 1.5 8.5 16 17 - 11 1=9 1.25=8.8, 12 1.75 10.2 18 19 21 13.5 1=11 1.25=10.8 1.5=10.5, 14 2 12 21 22 - 15.5 1.5=12.5, \
    16 2 14 24 - 27 17.5 1=15 1.5=14.5, 18 2.5 15.5 27 - - 20 1.5=16.5 2=16, 20 2.5 17.5 30 - 32 22 1.5=18.5 2=18, \
    22 2.5 19.5 34 32 - 24 1.5=20.5 2=20, 24 3 21 36 - 41 26 1.5=22.5 2=22, 27 3 24 41 - - 30 2=25, 30 3.5 26.5 46 - 50 33 2=28, \
    33 3.5 29.5 50 - - 36 2=31, 36 4 32 55 - 60 39 3=33";

/// The size, its row in the table, and the pitch if one was typed.
fn thread(q: &str) -> Option<(u32, Vec<&'static str>, Option<f64>)> {
    static SHAPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^m? ?([0-9]+)(?: ?[x*] ?([0-9]+(?:\.[0-9]+)?))?$").unwrap());
    let q = q.trim().to_lowercase();
    let m = SHAPE.captures(&q)?;
    let (size, row) = table(THREADS).find(|e| e.0 == &m[1])?;
    Some((size.parse().ok()?, row, m.get(2).and_then(|p| p.as_str().parse().ok())))
}

/// "m12", "m12x1.5", "1/2 unc" or "10-32": the drill for tapping it. None if it isn't in the tables.
pub fn tap(q: &str) -> Option<String> {
    metric_tap(q).or_else(|| Some(inch(q)?.threads.join(", ")))
}

fn metric_tap(q: &str) -> Option<String> {
    let (size, row, pitch) = thread(q)?;
    let pitch = pitch.map_or(row[0].to_string(), |p| p.to_string());
    let fine = || row[6..].iter().filter_map(|f| f.split_once('=')).find(|f| f.0 == pitch).map(|f| f.1);
    let drill = if pitch == row[0] { row[1] } else { fine()? };
    Some(format!("M{size} x {pitch}: {drill} mm drill"))
}

/// "m12" or "1/2": the spanner and the clearance hole.
pub fn bolt(q: &str) -> Option<String> {
    metric_bolt(q).or_else(|| inch_bolt(q))
}

fn metric_bolt(q: &str) -> Option<String> {
    let (size, row, None) = thread(q)? else { return None };
    let (spanner, older, structural, hole) = (row[2], row[3], row[4], row[5]);
    let other = [("older", older), ("structural", structural)].into_iter().filter(|o| o.1 != "-");
    let other = other.map(|(k, n)| format!("{k} {n} mm")).collect::<Vec<_>>().join(", ");
    let other = if other.is_empty() { other } else { format!(" ({other})") };
    // AS 4100 lets the hole be 2 mm bigger than the bolt, or 3 mm over M24.
    let most = (size + if size > 24 { 3 } else { 2 }).to_string();
    let site = if structural == "-" || most == hole {
        String::new()
    } else {
        format!(" (structural {most} mm)")
    };
    Some(format!("M{size}: {spanner} mm spanner{other}, {hole} mm hole{site}"))
}

/// Each inch thread: size, UNC threads per inch and drill in millimetres, the same for UNF, then in inches the spanner,
/// the spanner of a high-strength structural bolt, and the clearance hole. The numbered screws have no hexagon head.
const INCH: &str = "#4 40 2.35 48 2.4, #6 32 2.85 40 2.95, #8 32 3.5 36 3.5, #10 24 3.9 32 4.1, \
    1/4 20 5.1 28 5.5 7/16 - 9/32, 5/16 18 6.6 24 6.9 1/2 - 11/32, 3/8 16 8 24 8.5 9/16 - 13/32, 7/16 14 9.4 20 9.9 5/8 - 15/32, \
    1/2 13 10.8 20 11.5 3/4 7/8 9/16, 9/16 12 12.2 18 12.9 13/16 - 5/8, 5/8 11 13.5 18 14.5 15/16 1-1/16 11/16, \
    3/4 10 16.5 16 17.5 1-1/8 1-1/4 13/16, 7/8 9 19.5 14 20.4 1-5/16 1-7/16 15/16, 1 8 22.25 12 23.25 1-1/2 1-5/8 1-3/32, \
    1-1/8 7 25 12 26.5 1-11/16 1-13/16 1-7/32, 1-1/4 7 28 12 29.5 1-7/8 2 1-11/32, 1-3/8 6 30.75 12 32.75 2-1/16 2-3/16 1-1/2, \
    1-1/2 6 34 12 36 2-1/4 2-3/8 1-5/8";

struct Inch {
    size: &'static str,
    row: Vec<&'static str>,
    /// What to say about each of its threads that was meant.
    threads: Vec<String>,
}

/// Both threads are meant, unless the threads per inch or the series say which. None if there is no such thread.
fn inch(q: &str) -> Option<Inch> {
    static SHAPE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"^(#|no\.? ?)?([0-9]+/[0-9]+|[0-9]+(?:[ -][0-9]+/[0-9]+)?) ?("|inch|in)?(?: ?[x-] ?([0-9]+))? ?(unc|unf)?$"#).unwrap());
    let q = q.trim().to_lowercase();
    let m = SHAPE.captures(&q)?;
    let (number, unit, per_inch, series) = (m.get(1), m.get(3), m.get(4), m.get(5));
    // A whole number says too little by itself: 10 could be M10.
    if number.or(unit).or(per_inch).or(series).is_none() && !m[2].contains('/') {
        return None;
    }
    let size = m[2].replace(' ', "-");
    let find = |name: &str| table(INCH).find(|e| e.0 == name);
    let screw = || find(&format!("#{size}"));
    let (name, row) = match (number, unit) {
        (Some(_), _) => screw()?,
        (None, None) => screw().or_else(|| find(&size))?,
        _ => find(&size)?,
    };
    let is = |typed: Option<regex::Match>, s: &str| typed.is_none_or(|t| t.as_str() == s);
    let threads = [("unc", row[0], row[1]), ("unf", row[2], row[3])].into_iter();
    let threads = threads.filter(|t| is(series, t.0) && is(per_inch, t.1));
    let l: Vec<String> = threads
        .map(|(k, n, drill)| format!("{}-{n} {}: {drill} mm drill", spaced(name), k.to_uppercase()))
        .collect();
    (!l.is_empty()).then_some(Inch { size: name, row, threads: l })
}

/// The spanner and the hole are the same for UNC and UNF.
fn inch_bolt(q: &str) -> Option<String> {
    let Inch { size, row, .. } = inch(q)?;
    let [spanner, structural, hole] = row[4..] else { return None };
    let site = if structural == "-" {
        String::new()
    } else {
        format!(" (structural {} in)", spaced(structural))
    };
    let mm = rounded(inches(hole)? * 25.4, 1);
    Some(format!(
        "{} in: {} in spanner{site}, {} in hole ({mm} mm)",
        spaced(size),
        spaced(spanner),
        spaced(hole)
    ))
}

/// "1-1/4" in the table is shown as "1 1/4".
fn spaced(s: &str) -> String {
    s.replace('-', " ")
}

/// "1-3/32" as a number.
fn inches(s: &str) -> Option<f64> {
    let (whole, part) = s.split_once('-').unwrap_or(("0", s));
    let (a, b) = part.split_once('/')?;
    Some(whole.parse::<f64>().ok()? + a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)
}
