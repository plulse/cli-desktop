//! The text that is selected in another program.

/// On Wayland the desktop knows it without anything being copied. GNOME doesn't tell other programs.
#[cfg(target_os = "linux")]
pub fn text() -> Result<String, String> {
    use std::io::Read;
    use wl_clipboard_rs::paste::{get_contents, ClipboardType, Error, MimeType, Seat};
    match get_contents(ClipboardType::Primary, Seat::Unspecified, MimeType::Text) {
        Ok((pipe, _)) => {
            let mut b = vec![];
            pipe.take(1_000_000).read_to_end(&mut b).map_err(|e| e.to_string())?;
            Ok(String::from_utf8_lossy(&b).into())
        }
        Err(Error::NoSeats | Error::ClipboardEmpty | Error::NoMimeType) => Ok(String::new()),
        Err(Error::PrimarySelectionUnsupported | Error::MissingProtocol { .. }) => Err("this desktop doesn't share what is selected".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// Windows only gives it to a program that copies it. Ctrl+Insert does that, and unlike Ctrl+C it never stops what
/// is running in a terminal. Text that was on the clipboard before is put back.
#[cfg(windows)]
pub fn text() -> Result<String, String> {
    use std::time::Duration;
    use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let wait = || std::thread::sleep(Duration::from_millis(20));
    // Safe: none of these take pointers, but for SendInput, which reads one live INPUT.
    let held = || {
        [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .iter()
            .any(|k| unsafe { GetAsyncKeyState(i32::from(*k)) } < 0)
    };
    // The keys of the shortcut itself have to be let go first.
    for _ in 0..100 {
        if !held() {
            break;
        }
        wait();
    }
    if held() {
        return Err("let go of the keys and try again".into());
    }
    let mut c = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let before = c.get_text().ok();
    let count = unsafe { GetClipboardSequenceNumber() };
    let send = |k: VIRTUAL_KEY, flags| {
        let i = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: k,
                    // Some programs go by where the key is.
                    wScan: unsafe { MapVirtualKeyW(k.into(), MAPVK_VK_TO_VSC) } as u16,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
        wait();
    };
    // Letting go of alt can put a program in its menu, which takes the first keys that follow.
    for _ in 0..3 {
        wait();
        send(VK_CONTROL, 0);
        send(VK_INSERT, KEYEVENTF_EXTENDEDKEY);
        send(VK_INSERT, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
        send(VK_CONTROL, KEYEVENTF_KEYUP);
        for _ in 0..20 {
            wait();
            if unsafe { GetClipboardSequenceNumber() } != count {
                // Whoever is copying may not have finished.
                wait();
                wait();
                let s = c.get_text().unwrap_or_default();
                if let Some(b) = before {
                    let _ = c.set_text(b);
                }
                return Ok(s);
            }
        }
    }
    Ok(String::new())
}
