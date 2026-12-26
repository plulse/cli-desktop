//! The cases in answers/ that all three apps have to pass. sizes.json is for apps that read text from elsewhere, which
//! this one doesn't.
use cli_core::{calc, steel, units};
use serde_json::{json, Value};

fn cases(f: &str) -> Vec<Value> {
    let p = format!("{}/../answers/{f}.json", env!("CARGO_MANIFEST_DIR"));
    let l: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    assert!(l.len() > 5);
    l
}

fn check(f: &str, answer: impl Fn(&str) -> Option<String>) {
    for c in cases(f) {
        assert_eq!(json!(answer(c["ask"].as_str().unwrap())), c["answer"], "{}", c["ask"]);
    }
}

#[test]
fn sums() {
    check("sums", calc::eval);
}

#[test]
fn conversions() {
    check("units", units::convert);
}

#[test]
fn weights() {
    check("weights", |q| units::plate(q).or_else(|| steel::weigh(q)));
}

#[test]
fn threads() {
    check("threads", |q| match q.split_once(' ').unwrap() {
        ("tap", m) => steel::tap(m),
        (_, m) => steel::bolt(m),
    });
}

#[test]
fn every_section() {
    for c in cases("sections") {
        let name = c["name"].as_str().unwrap();
        assert_eq!(steel::weigh(name), Some(format!("{} kg/m ({name})", c["kg"].as_f64().unwrap())));
    }
}

#[test]
fn every_bolt() {
    for b in cases("bolts") {
        let size = b["size"].as_str().unwrap();
        let mm = |k: &str| b[k].as_f64().map(|n| format!("{n} mm"));
        let need = |k: &str| mm(k).unwrap();
        assert_eq!(
            steel::tap(size),
            Some(format!("{size} x {}: {} drill", b["pitch"].as_f64().unwrap(), need("drill")))
        );
        for (pitch, drill) in b["fine"].as_object().unwrap() {
            assert_eq!(steel::tap(&format!("{size}x{pitch}")), Some(format!("{size} x {pitch}: {drill} mm drill")));
        }
        let other: Vec<String> = ["older", "structural"]
            .iter()
            .filter_map(|k| Some(format!("{k} {}", mm(&format!("{k} spanner"))?)))
            .collect();
        let other = if other.is_empty() {
            String::new()
        } else {
            format!(" ({})", other.join(", "))
        };
        let site = mm("structural hole").filter(|h| *h != need("hole"));
        let site = site.map_or(String::new(), |h| format!(" (structural {h})"));
        assert_eq!(
            steel::bolt(size),
            Some(format!("{size}: {} spanner{other}, {} hole{site}", need("spanner"), need("hole")))
        );
    }
}

#[test]
fn every_inch_thread() {
    for b in cases("inch") {
        let size = b["size"].as_str().unwrap();
        let both = ["unc", "unf"].map(|k| format!("{size}-{} {}: {} mm drill", b[k], k.to_uppercase(), b[format!("{k} drill")]));
        assert_eq!(steel::tap(&format!("{size} unc")).as_ref(), Some(&both[0]));
        assert_eq!(steel::tap(&format!("{size}-{}", b["unf"])).as_ref(), Some(&both[1]));
        let unit = if size.contains(['#', '/']) { "" } else { " in" };
        assert_eq!(steel::tap(&format!("{size}{unit}")), Some(both.join(", ")));
        let bolt = steel::bolt(&format!("{size} unc"));
        let Some(spanner) = b["spanner"].as_str() else {
            assert_eq!(bolt, None);
            continue;
        };
        let site = b["structural spanner"].as_str().map_or(String::new(), |s| format!(" (structural {s} in)"));
        let want = format!("{size} in: {spanner} in spanner{site}, {} in hole (", b["hole"].as_str().unwrap());
        assert!(bolt.as_ref().unwrap().starts_with(&want), "{bolt:?}");
    }
}

#[test]
fn endless_numbers() {
    let long = "9".repeat(400);
    for q in [
        format!("{long}x{long}x{long} rhs"),
        format!("{long}x5 flat"),
        format!("310ub40.4 {long}m x4"),
        format!("310ub{long}"),
        format!("{long}ub"),
    ] {
        steel::weigh(&q);
    }
    assert_eq!(units::convert(&format!("{long}mm in")), None);
    assert_eq!(steel::tap(&format!("m12x{long}")), None);
    assert_eq!(steel::bolt(&long), None);
    assert_eq!(steel::tap(&format!("{long}/{long}-{long} unc")), None);
}
