//! Sums such as "2400/3", with the launcher's rules and rounding.
use regex::Regex;
use std::sync::LazyLock;

static SUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9\s.+*/()-]*[0-9][0-9\s.+*/()-]*$").unwrap());
static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+\.?[0-9]*|\.[0-9]+|[-+*/()]").unwrap());
/// Brackets inside brackets, so that a very long line can't use up the stack.
const DEEPEST: usize = 200;

pub fn looks_like_sum(q: &str) -> bool {
    SUM.is_match(q)
}

/// The answer as text, or None if the sum is not complete.
pub fn eval(q: &str) -> Option<String> {
    let parts: Vec<&str> = PART.find_iter(q).map(|m| m.as_str()).collect();
    if parts.concat() != q.split_whitespace().collect::<String>() {
        return None;
    }
    let mut r = Reader { parts, at: 0, depth: 0 };
    let v = r.sum()?;
    (r.at == r.parts.len() && v.is_finite()).then(|| rounded(v, 6))
}

struct Reader<'a> {
    parts: Vec<&'a str>,
    at: usize,
    depth: usize,
}

impl Reader<'_> {
    fn take(&mut self) -> Option<&str> {
        self.at += 1;
        self.parts.get(self.at - 1).copied()
    }

    fn one_of(&mut self, a: &str, b: &str) -> Option<bool> {
        let x = *self.parts.get(self.at)?;
        if x != a && x != b {
            return None;
        }
        self.at += 1;
        Some(x == a)
    }

    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        while let Some(plus) = self.one_of("+", "-") {
            let next = self.product()?;
            v = if plus { v + next } else { v - next };
        }
        Some(v)
    }

    fn product(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        while let Some(times) = self.one_of("*", "/") {
            let next = self.atom()?;
            v = if times { v * next } else { v / next };
        }
        Some(v)
    }

    fn atom(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let v = match self.take()? {
            "(" => {
                let v = self.sum()?;
                (self.take()? == ")").then_some(v)
            }
            "-" => self.atom().map(|v| -v),
            x => x.parse().ok(),
        };
        self.depth -= 1;
        v
    }
}

/// Rounded half up from the exact value, as Java's BigDecimal does, with no zeros at the end.
/// Rust's own rounding goes to the even digit, so 0.5 to no places would be 0 and not 1.
pub fn rounded(v: f64, places: usize) -> String {
    let exact = format!("{:.1080}", v.abs());
    let (whole, part) = exact.split_once('.').unwrap();
    let mut digits: Vec<u8> = whole.bytes().chain(part.bytes().take(places)).map(|b| b - b'0').collect();
    if part.as_bytes()[places] >= b'5' {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, 1);
                break;
            }
            i -= 1;
            if digits[i] < 9 {
                digits[i] += 1;
                break;
            }
            digits[i] = 0;
        }
    }
    let s: String = digits.iter().map(|d| (d + b'0') as char).collect();
    let (whole, part) = s.split_at(s.len() - places);
    let part = part.trim_end_matches('0');
    let s = if part.is_empty() { whole.to_string() } else { format!("{whole}.{part}") };
    if v < 0.0 && s != "0" {
        format!("-{s}")
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums() {
        for (q, want) in [
            ("2400/3", "800"),
            ("(2+3)*-4", "-20"),
            ("0.1 + 0.2", "0.3"),
            ("2+3*4", "14"),
            ("100000*10000", "1000000000"),
            ("10-5-2", "3"),
            ("12*(3+4)", "84"),
            ("0-0", "0"),
            ("-0.0000001", "0"),
            ("2/3", "0.666667"),
            ("0.0000005", "0"),
        ] {
            assert_eq!(eval(q).as_deref(), Some(want), "{q}");
        }
        for bad in ["2+", "1/0", "(2", "2 3", "1.2.3", ")(1", "", "()"] {
            assert_eq!(eval(bad), None, "{bad}");
        }
        assert_eq!(eval(&"(".repeat(100_000)), None);
        assert_eq!(eval(&"-".repeat(100_000)), None);
        assert_eq!(eval(&vec!["1"; 5000].join("+")).as_deref(), Some("5000"));
    }

    #[test]
    fn halves_go_up() {
        assert_eq!(rounded(0.5, 0), "1");
        assert_eq!(rounded(2.5, 0), "3");
        assert_eq!(rounded(-2.5, 0), "-3");
        assert_eq!(rounded(9.996, 2), "10");
        assert_eq!(rounded(1.005, 2), "1"); // the nearest double is a little under 1.005
    }
}
