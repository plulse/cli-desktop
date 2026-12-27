//! Notes and tasks as plain text, a Word document, or a table for a spreadsheet.
use crate::due::{Due, Repeat};
use crate::notes::{live, Item};

struct Line {
    mark: &'static str,
    text: String,
    more: String,
}

/// When it is due. The day in the file for one with a target means nothing to anyone, unless just this one was moved.
fn set(i: &Item) -> Option<Due> {
    let target = matches!(i.repeat(), Some(Repeat::Target(..)));
    i.due().filter(|_| !target || i.slot().is_some())
}

fn lines(items: &[Item], note: bool) -> Vec<Line> {
    live(items, note)
        .into_iter()
        .map(|i| {
            let due = set(i).filter(|_| !i.done).map(|d| format!("due {}", d.to_string().replace('T', " ")));
            let more: Vec<String> = due.into_iter().chain(i.repeat().map(|r| r.words())).collect();
            Line {
                mark: if note {
                    "-"
                } else if i.done {
                    "[x]"
                } else {
                    "[ ]"
                },
                text: i.text.clone(),
                more: more.join(", "),
            }
        })
        .collect()
}

pub fn text(items: &[Item]) -> String {
    let mut s = String::new();
    for (title, note) in [("TASKS", false), ("NOTES", true)] {
        s.push_str(title);
        s.push('\n');
        for l in lines(items, note) {
            // The lines of a long note stay together, under its first.
            let pad = format!("\n{}", " ".repeat(l.mark.len() + 1));
            let more = if l.more.is_empty() { String::new() } else { format!(" ({})", l.more) };
            s.push_str(&format!("{} {}{more}\n", l.mark, l.text.replace('\n', &pad)));
        }
        s.push('\n');
    }
    s.trim_end().to_string() + "\n"
}

/// The mark at the front tells Excel that it is UTF-8.
pub fn csv(items: &[Item]) -> String {
    let q = |s: &str| {
        // Excel would work out one that starts like a sum.
        let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.into() };
        format!("\"{}\"", s.replace('"', "\"\""))
    };
    let mut s = String::from("\u{feff}kind,text,done,due,repeats,pinned,tags\r\n");
    for note in [false, true] {
        for i in live(items, note) {
            let tags: Vec<String> = crate::notes::tags(&i.text).into_iter().collect();
            let yes = |b| if b { "yes" } else { "" };
            s.push_str(&format!(
                "{},{},{},{},{},{},{}\r\n",
                if note { "note" } else { "task" },
                q(&i.text),
                yes(i.done),
                set(i).map_or(String::new(), |d| d.to_string().replace('T', " ")),
                i.repeat().map_or(String::new(), |r| r.words()),
                yes(i.pinned()),
                q(&tags.join(" "))
            ));
        }
    }
    s
}

pub fn word(items: &[Item]) -> Vec<u8> {
    let clean = |s: &str| {
        let mut o = String::new();
        for c in s.chars() {
            match c {
                '&' => o.push_str("&amp;"),
                '<' => o.push_str("&lt;"),
                '>' => o.push_str("&gt;"),
                '\n' => o.push_str("</w:t><w:br/><w:t xml:space=\"preserve\">"),
                '\t' => o.push(' '),
                // Word refuses a document with any of these in it.
                c if (c as u32) < 32 || c == '\u{fffe}' || c == '\u{ffff}' => {}
                c => o.push(c),
            }
        }
        o
    };
    let mut body = String::new();
    for (title, note) in [("Tasks", false), ("Notes", true)] {
        body.push_str(&format!(
            "<w:p><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"120\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>{title}</w:t></w:r></w:p>"
        ));
        for l in lines(items, note) {
            let mark = match l.mark {
                "[x]" => "\u{2612}",
                "[ ]" => "\u{2610}",
                _ => "\u{2022}",
            };
            let more = if l.more.is_empty() {
                String::new()
            } else {
                format!(
                    "<w:r><w:rPr><w:color w:val=\"666666\"/></w:rPr><w:t xml:space=\"preserve\">  {}</w:t></w:r>",
                    clean(&l.more)
                )
            };
            body.push_str(&format!(
                "<w:p><w:pPr><w:ind w:left=\"360\" w:hanging=\"360\"/></w:pPr><w:r><w:t>{mark}</w:t><w:tab/><w:t xml:space=\"preserve\">{}</w:t></w:r>{more}</w:p>",
                clean(&l.text)
            ));
        }
    }
    const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let types = format!("{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>");
    let rels = format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>");
    let doc = format!("{HEAD}<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"709\" w:footer=\"709\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>");
    zip(&[("[Content_Types].xml", types), ("_rels/.rels", rels), ("word/document.xml", doc)])
}

/// A zip file with nothing squeezed, which is all that a Word document needs.
fn zip(files: &[(&str, String)]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, s) in files {
        let at = out.len() as u32;
        let mut about = Vec::new();
        for n in [20u16, 0x800, 0, 0, 0x5c21] {
            about.extend(n.to_le_bytes());
        }
        for n in [crc32fast::hash(s.as_bytes()), s.len() as u32, s.len() as u32] {
            about.extend(n.to_le_bytes());
        }
        about.extend((name.len() as u16).to_le_bytes());
        about.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&about);
        out.extend(name.as_bytes());
        out.extend(s.as_bytes());
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&about);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    let n = files.len() as u16;
    out.extend(&list);
    out.extend(b"PK\x05\x06\x00\x00\x00\x00");
    out.extend(n.to_le_bytes());
    out.extend(n.to_le_bytes());
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{due::Plan, notes::Book};

    #[test]
    fn exports() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 25).unwrap().and_hms_opt(10, 0, 0).unwrap();
        let mut b = Book::default();
        b.add_task(&Plan::split("bins #home every mon 7am", now), 1);
        b.add_task(&Plan::split("gym 5 times a week", now), 1);
        b.add(false, "=1+1 \"quoted\", <b> & more", 2);
        b.add(true, "first line\n  second\u{1} 6mm", 3);
        assert_eq!(
            text(&b.items),
            "TASKS\n[ ] bins #home (due 2026-12-28 07:00, every week)\n[ ] gym (5 times a week)\n[ ] =1+1 \"quoted\", <b> & more\n\nNOTES\n- first line\n    second\u{1} 6mm\n"
        );
        assert_eq!(csv(&b.items), "\u{feff}kind,text,done,due,repeats,pinned,tags\r\ntask,\"bins #home\",,2026-12-28 07:00,every week,,\"#home\"\r\ntask,\"gym\",,,5 times a week,,\"\"\r\ntask,\"'=1+1 \"\"quoted\"\", <b> & more\",,,,,\"\"\r\nnote,\"first line\n  second\u{1} 6mm\",,,,,\"\"\r\n");
        let w = word(&b.items);
        if let Some(p) = std::env::var_os("EXPORT_TO") {
            std::fs::write(p, &w).unwrap();
        }
        let s = String::from_utf8_lossy(&w);
        assert!(s.contains("&lt;b&gt; &amp; more") && s.contains("first line</w:t><w:br/>") && !s.contains("second\u{1}"));
    }
}
