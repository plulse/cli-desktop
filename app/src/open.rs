//! Programs, folders and sites that can be opened by name.
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// As the system shows it.
    pub name: String,
    /// What the system knows it by.
    pub id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Program(Program),
    Path(PathBuf),
    Site(String),
}

/// The best matches first: the whole name, its start, the start of a word in it, then anywhere.
pub fn matching<'a>(all: &'a [Program], q: &str) -> Vec<&'a Program> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let mut l: Vec<(usize, &Program)> = all
        .iter()
        .filter_map(|p| {
            let n = p.name.to_lowercase();
            let rank = if n == q {
                0
            } else if n.starts_with(&q) {
                1
            } else if n.split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && w.starts_with(&q)) || n.contains(&format!(" {q}")) {
                2
            } else if n.contains(&q) {
                3
            } else {
                return None;
            };
            Some((rank, p))
        })
        .collect();
    l.sort_by_key(|(rank, p)| (*rank, p.name.len(), p.name.to_lowercase()));
    l.into_iter().map(|(_, p)| p).collect()
}

/// What some words mean: a path, a program, a folder in the user's own, or a site.
pub fn find(q: &str, programs: &[Program], home: Option<&Path>) -> Option<Target> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(https?://|mailto:)\S+$").unwrap());
    static SITE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(localhost(:\d+)?|([a-z0-9-]+\.)+[a-z]{2,}(:\d+)?)([/?#]\S*)?$").unwrap());
    let q = q.trim();
    if LINK.is_match(q) {
        return Some(Target::Site(q.into()));
    }
    let path = match (q.strip_prefix('~'), home) {
        (Some(rest), Some(h)) if rest.is_empty() || rest.starts_with(['/', '\\']) => h.join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(q),
    };
    if path.is_absolute() {
        return path.exists().then_some(Target::Path(path));
    }
    let l = matching(programs, q);
    let named = |p: &&Program| p.name.eq_ignore_ascii_case(q);
    if let Some(p) = l.first().copied().filter(named) {
        return Some(Target::Program(p.clone()));
    }
    let own = home.and_then(|h| std::fs::read_dir(h).ok()).and_then(|mut d| {
        d.find_map(|e| {
            let e = e.ok()?;
            e.file_name().to_string_lossy().eq_ignore_ascii_case(q).then(|| e.path())
        })
    });
    if let Some(p) = own {
        return Some(Target::Path(p));
    }
    if let Some(p) = l.first() {
        return Some(Target::Program((*p).clone()));
    }
    SITE.is_match(q).then(|| Target::Site(format!("https://{q}")))
}

pub fn search(words: &str) -> Target {
    let mut s = String::from("https://www.google.com/search?q=");
    for b in words.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => s.push(b.into()),
            b' ' => s.push('+'),
            b => s.push_str(&format!("%{b:02X}")),
        }
    }
    Target::Site(s)
}

impl Target {
    pub fn words(&self) -> String {
        match self {
            Target::Program(p) => p.name.clone(),
            Target::Path(p) => p.display().to_string(),
            Target::Site(s) => s.clone(),
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;
    use gtk::gio::{prelude::*, AppInfo, AppLaunchContext, File};

    pub fn programs() -> Vec<Program> {
        let l = AppInfo::all().into_iter().filter(|a| a.should_show());
        l.filter_map(|a| {
            Some(Program {
                name: a.display_name().into(),
                id: a.id()?.into(),
            })
        })
        .collect()
    }

    /// The settings that this program needs for its own windows are not for others.
    fn clean() -> AppLaunchContext {
        let c = AppLaunchContext::new();
        c.unsetenv("WEBKIT_DMABUF_RENDERER_FORCE_SHM");
        c
    }

    pub fn open(t: &Target) -> Result<(), String> {
        let go = |uri: &str| AppInfo::launch_default_for_uri(uri, Some(&clean())).map_err(|e| e.to_string());
        match t {
            Target::Site(s) => go(s),
            Target::Path(p) => go(&File::for_path(p).uri()),
            Target::Program(p) => {
                let a = AppInfo::all().into_iter().find(|a| a.id().is_some_and(|i| i == p.id.as_str()));
                a.ok_or("it is no longer installed")?.launch(&[], Some(&clean())).map_err(|e| e.to_string())
            }
        }
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::os::windows::{ffi::OsStrExt, process::CommandExt};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    const NO_WINDOW: u32 = 0x0800_0000;

    /// Everything on the Start menu. Where PowerShell isn't allowed, only the shortcuts there.
    pub fn programs() -> Vec<Program> {
        let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ForEach-Object { $_.Name + \"`t\" + $_.AppID }";
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(NO_WINDOW)
            .output();
        let l: Vec<Program> = out
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.trim().trim_start_matches('\u{feff}').split_once('\t'))
            .map(|(name, id)| Program {
                name: name.into(),
                id: format!("shell:AppsFolder\\{id}"),
            })
            .collect();
        if !l.is_empty() {
            return l;
        }
        let mut l = vec![];
        for base in ["ProgramData", "APPDATA"] {
            if let Some(d) = std::env::var_os(base) {
                links(&Path::new(&d).join("Microsoft\\Windows\\Start Menu\\Programs"), 0, &mut l);
            }
        }
        l
    }

    fn links(dir: &Path, deep: u32, l: &mut Vec<Program>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() && deep < 5 {
                links(&p, deep + 1, l);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                if let Some(n) = p.file_stem() {
                    l.push(Program {
                        name: n.to_string_lossy().into(),
                        id: p.display().to_string(),
                    });
                }
            }
        }
    }

    pub fn open(t: &Target) -> Result<(), String> {
        let what = match t {
            Target::Site(s) => s.into(),
            Target::Path(p) => p.as_os_str().to_owned(),
            Target::Program(p) => (&p.id).into(),
        };
        let wide: Vec<u16> = what.encode_wide().chain([0]).collect();
        let none = std::ptr::null();
        // Safe: `wide` ends in a zero and lives until the call is over.
        let r = unsafe { ShellExecuteW(std::ptr::null_mut(), none, wide.as_ptr(), none, none, SW_SHOWNORMAL) };
        if r as usize > 32 {
            Ok(())
        } else {
            Err(format!("Windows could not open it (error {})", r as usize))
        }
    }
}

pub use system::{open, programs};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding() {
        let l: Vec<Program> = ["Firefox", "LibreOffice Writer", "Files", "Profile Editor", "Outlook (new)"]
            .iter()
            .map(|n| Program {
                name: n.to_string(),
                id: n.to_string(),
            })
            .collect();
        let names = |q| matching(&l, q).iter().map(|p| p.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("fi"), ["Files", "Firefox", "Profile Editor", "LibreOffice Writer"]);
        assert_eq!(names("writer"), ["LibreOffice Writer"]);
        assert!(names("").is_empty());

        let home = std::env::temp_dir().join(format!("cli-desktop-home-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        let f = |q| find(q, &l, Some(&home));
        assert_eq!(f("outlook"), Some(Target::Program(l[4].clone())));
        assert_eq!(f("documents"), Some(Target::Path(home.join("Documents"))));
        assert_eq!(f("~/Documents"), Some(Target::Path(home.join("Documents"))));
        assert_eq!(f("~/Nothing"), None);
        assert_eq!(f("example.com/a?b"), Some(Target::Site("https://example.com/a?b".into())));
        assert_eq!(f("http://example.com"), Some(Target::Site("http://example.com".into())));
        for bad in ["order plate", "6.30", "javascript:alert(1)", "file:///etc/passwd", ""] {
            assert_eq!(f(bad), None, "{bad}");
        }
        assert_eq!(search("a&b é").words(), "https://www.google.com/search?q=a%26b+%C3%A9");
        std::fs::remove_dir_all(home).unwrap();
    }
}
