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
    // Safe: none of these take pointers, but for SendInput, which reads a live list of the length given.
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
    let key = |k: VIRTUAL_KEY, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: k,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let up = KEYEVENTF_KEYUP;
    let far = KEYEVENTF_EXTENDEDKEY;
    let l = [key(VK_CONTROL, 0), key(VK_INSERT, far), key(VK_INSERT, far | up), key(VK_CONTROL, up)];
    unsafe { SendInput(l.len() as u32, l.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    for _ in 0..40 {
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
    Ok(String::new())
}
