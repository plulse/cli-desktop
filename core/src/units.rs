//! Unit conversion and plate weights, with the launcher's wording and rounding.
use crate::calc::rounded;
use regex::Regex;
use std::sync::LazyLock;

/// Name, what it measures, its size in the base unit, and where its zero is.
const UNITS: &[(&str, &str, f64, f64)] = &[
    ("mm", "length", 0.001, 0.0),
    ("cm", "length", 0.01, 0.0),
    ("m", "length", 1.0, 0.0),
    ("km", "length", 1000.0, 0.0),
    ("in", "length", 0.0254, 0.0),
    ("ft", "length", 0.3048, 0.0),
    ("yd", "length", 0.9144, 0.0),
    ("mi", "length", 1609.344, 0.0),
    ("g", "mass", 0.001, 0.0),
    ("kg", "mass", 1.0, 0.0),
    ("t", "mass", 1000.0, 0.0),
    ("lb", "mass", 0.45359237, 0.0),
    ("oz", "mass", 0.028349523125, 0.0),
    ("kpa", "pressure", 1e3, 0.0),
    ("mpa", "pressure", 1e6, 0.0),
    ("bar", "pressure", 1e5, 0.0),
    ("psi", "pressure", 6894.757293168, 0.0),
    ("n", "force", 1.0, 0.0),
    ("kn", "force", 1000.0, 0.0),
    ("lbf", "force", 4.4482216152605, 0.0),
    ("nm", "torque", 1.0, 0.0),
    ("ftlb", "torque", 1.3558179483314, 0.0),
    ("ml", "volume", 0.001, 0.0),
    ("l", "volume", 1.0, 0.0),
    ("gal", "volume", 3.785411784, 0.0),
    ("kmh", "speed", 1.0 / 3.6, 0.0),
    ("mph", "speed", 0.44704, 0.0),
    ("ms", "speed", 1.0, 0.0),
    ("c", "temperature", 1.0, 273.15),
    ("f", "temperature", 5.0 / 9.0, 459.67 * 5.0 / 9.0),
];

static CONVERT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^(-?[0-9]+(?:\.[0-9]+)?|-?\.[0-9]+)\s*([a-z/"]+)\s+(?:(?:to|in)\s+)?([a-z/"]+)$"#).unwrap());
static PLATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]+(?:\.[0-9]+)?)\s*[x*]\s*([0-9]+(?:\.[0-9]+)?)\s*[x*]\s*([0-9]+(?:\.[0-9]+)?)((?:\s+\S+)*)$").unwrap());

fn usual(name: &str) -> &str {
    match name {
        "inch" | "inches" | "\"" => "in",
        "feet" | "foot" => "ft",
        "lbs" => "lb",
        "tonne" | "tonnes" => "t",
        "litres" => "l",
        "kph" | "km/h" => "kmh",
        "m/s" => "ms",
        "metres" => "m",
        x => x,
    }
}

/// "25.4mm in" or "80 kg to lb". None if this is not a conversion.
pub fn convert(q: &str) -> Option<String> {
    let q = q.trim().to_lowercase();
    let m = CONVERT.captures(&q)?;
    let find = |n: &str| UNITS.iter().find(|u| u.0 == usual(n));
    let (from, to) = (find(&m[2])?, find(&m[3])?);
    if from.1 != to.1 {
        return Some(format!("{} and {} don't measure the same thing", &m[2], &m[3]));
    }
    let n: f64 = m[1].parse().ok()?;
    let v = (n * from.2 + from.3 - to.3) / to.2;
    v.is_finite().then(|| format!("{} {}", tidy(v), to.0))
}

/// Five significant figures, but never fewer than the whole number.
pub fn tidy(v: f64) -> String {
    rounded(v, (5 - before(v)).clamp(0, 8) as usize)
}

/// That many significant figures, also where that rounds the whole number, so 1234 to three is 1230.
pub fn figures(v: f64, n: i64) -> String {
    let more = before(v) - n;
    if more <= 0 {
        return rounded(v, -more as usize);
    }
    rounded(v / 10f64.powi(more as i32), 0) + &"0".repeat(more as usize)
}

/// How many digits come before the point. Less than none counts the zeros after it.
fn before(v: f64) -> i64 {
    let exact = format!("{:.1080}", v.abs());
    let (whole, part) = exact.split_once('.').unwrap();
    if whole != "0" {
        whole.len() as i64
    } else {
        // Nothing before the point: count the zeros after it. Nought itself has one digit.
        part.find(|c| c != '0').map_or(1, |z| -(z as i64))
    }
}

/// "2400x1200x6" in millimetres, then a metal or a quantity if wanted. None if it can't be read.
pub fn plate(q: &str) -> Option<String> {
    let q = q.trim().to_lowercase();
    let m = PLATE.captures(&q)?;
    let (mut metal, mut density, mut count) = ("steel", 7850.0, 1i32);
    for w in m[4].split_whitespace() {
        match w {
            "steel" => (metal, density) = ("steel", 7850.0),
            "stainless" => (metal, density) = ("stainless", 8000.0),
            "alu" => (metal, density) = ("alu", 2700.0),
            "aluminium" => (metal, density) = ("aluminium", 2700.0),
            w => count = w.strip_prefix('x').unwrap_or(w).parse().ok().filter(|n| *n > 0)?,
        }
    }
    let mut each = 1.0;
    for i in 1..=3 {
        each *= m[i].parse::<f64>().ok()?;
    }
    each = each * 1e-9 * density;
    if !each.is_finite() {
        return None;
    }
    let many = if count > 1 {
        format!(" each, {} kg for {count}", tidy(each * count as f64))
    } else {
        String::new()
    };
    Some(format!("{} kg{many} ({metal}, {density} kg/m3)", tidy(each)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units() {
        for (q, want) in [
            ("25.4mm in", "1 in"),
            ("25.4 mm to in", "1 in"),
            ("80kg lb", "176.37 lb"),
            ("100c f", "212 f"),
            ("-40 f c", "-40 c"),
            ("100 nm ftlb", "73.756 ftlb"),
            ("1mm in", "0.03937 in"),
            ("1km mm", "1000000 mm"),
            ("5kg mm", "kg and mm don't measure the same thing"),
            ("0 mm in", "0 in"),
            ("60 mph km/h", "96.561 kmh"),
            ("1\" mm", "25.4 mm"),
        ] {
            assert_eq!(convert(q).as_deref(), Some(want), "{q}");
        }
        for q in ["2 factory", "2400/3", "3 my files"] {
            assert_eq!(convert(q), None, "{q}");
        }
    }

    #[test]
    fn significant_figures() {
        for (v, want) in [(1234.0, "1230"), (999.5, "1000"), (13.349, "13.3"), (0.012345, "0.0123"), (7.0, "7")] {
            assert_eq!(figures(v, 3), want, "{v}");
        }
    }

    #[test]
    fn plates() {
        assert_eq!(plate("2400x1200x6").unwrap(), "135.65 kg (steel, 7850 kg/m3)");
        assert_eq!(plate("2400 x 1200 x 6 alu x4").unwrap(), "46.656 kg each, 186.62 kg for 4 (alu, 2700 kg/m3)");
        assert_eq!(
            plate("2400x1200x6 stainless x4").unwrap(),
            "138.24 kg each, 552.96 kg for 4 (stainless, 8000 kg/m3)"
        );
        for bad in ["2400x1200", "2400x1200x6 cheese", "1x1x1 0"] {
            assert_eq!(plate(bad), None, "{bad}");
        }
    }
}
