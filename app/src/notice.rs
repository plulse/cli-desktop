//! Notifications, with buttons where the desktop shows them.
use notify_rust::{Notification, Urgency};

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Says something and goes away.
    Said,
    /// Stays until it has been seen.
    Alert,
    /// A task that has come due: its id, and when it was due.
    Due(String, String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub title: String,
    pub body: String,
    pub kind: Kind,
}

/// Shows it, and calls back with the button that is pressed: done, later, or default for the notice itself.
pub fn show(n: Notice, pressed: impl FnOnce(&str) + Send + 'static) {
    std::thread::spawn(move || {
        let mut b = Notification::new();
        b.appname("CLI Desktop").summary(&n.title).body(&n.body);
        #[cfg(target_os = "linux")]
        {
            use notify_rust::Hint;
            b.icon("cli-desktop").hint(Hint::DesktopEntry("cli-desktop".into())).action("default", "open");
            if n.kind != Kind::Said {
                b.hint(Hint::SoundName("alarm-clock-elapsed".into()));
            }
        }
        #[cfg(windows)]
        {
            // Windows only takes notifications from installed programs.
            if !cfg!(debug_assertions) {
                b.app_id("io.github.plulse.cli-desktop");
            }
            b.sound_name(if n.kind == Kind::Said { "Default" } else { "Reminder" });
        }
        if n.kind != Kind::Said {
            b.urgency(Urgency::Critical);
        }
        if let Kind::Due(..) = n.kind {
            b.action("done", "done").action("later", "in 1 hour");
        }
        match b.show() {
            Ok(h) => h.wait_for_action(pressed),
            Err(e) => eprintln!("no notification: {e}"),
        }
    });
}
