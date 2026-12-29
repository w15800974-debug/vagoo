//! Puts the final text into whatever window currently has focus.
use arboard::Clipboard;
use std::sync::Mutex;
use std::time::Duration;

/// The clipboard owner must stay alive on X11, so one instance is kept for the app's lifetime.
static CLIPBOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

fn with_clipboard<T>(f: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
    let mut guard = CLIPBOARD.lock().map_err(|_| "clipboard lock".to_string())?;
    if guard.is_none() {
        *guard = Some(Clipboard::new().map_err(|e| format!("کلیپ‌بورد در دسترس نیست: {e}"))?);
    }
    f(guard.as_mut().expect("clipboard initialised")).map_err(|e| format!("خطای کلیپ‌بورد: {e}"))
}

pub fn copy(text: &str) -> Result<(), String> {
    with_clipboard(|c| c.set_text(text.to_string()))
}

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

#[cfg(windows)]
mod os {
    use super::sleep;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

    fn input(vk: u16, scan: u16, flags: u32) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
        }
    }

    fn send(list: &[INPUT]) -> Result<(), String> {
        let sent = unsafe { SendInput(list.len() as u32, list.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
        if sent as usize == list.len() {
            Ok(())
        } else {
            Err("ویندوز اجازه‌ی ارسال کلید نداد (شاید پنجره‌ی مقصد با دسترسی ادمین اجرا شده).".into())
        }
    }

    /// Wait until the user releases the hotkey modifiers so they don't combine with our input.
    fn wait_modifiers() {
        for _ in 0..100 {
            let down = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
                .iter()
                .any(|&k| unsafe { GetAsyncKeyState(k as i32) } < 0);
            if !down {
                return;
            }
            sleep(20);
        }
    }

    fn tap(modifier: u16, key: u16) -> Result<(), String> {
        send(&[
            input(modifier, 0, 0),
            input(key, 0, 0),
            input(key, 0, KEYEVENTF_KEYUP),
            input(modifier, 0, KEYEVENTF_KEYUP),
        ])
    }

    /// KEYEVENTF_UNICODE is independent of the active keyboard layout.
    pub fn type_text(text: &str) -> Result<(), String> {
        wait_modifiers();
        let mut batch = Vec::new();
        for unit in text.replace("\r\n", "\n").encode_utf16() {
            if unit == u16::from(b'\n') {
                send(&batch)?;
                batch.clear();
                // Shift+Enter: a new line without "sending" the message in chat apps.
                tap(VK_SHIFT, VK_RETURN)?;
                sleep(5);
                continue;
            }
            batch.push(input(0, unit, KEYEVENTF_UNICODE));
            batch.push(input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            let high_surrogate = (0xD800..0xDC00).contains(&unit);
            if batch.len() >= 40 && !high_surrogate {
                send(&batch)?;
                batch.clear();
                sleep(8);
            }
        }
        if batch.is_empty() {
            Ok(())
        } else {
            send(&batch)
        }
    }

    pub fn can_paste() -> bool {
        true
    }

    pub fn send_paste() -> Result<(), String> {
        wait_modifiers();
        // Virtual-key V works with the Persian layout too.
        tap(VK_CONTROL, 0x56)
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::sleep;
    use evdev::{uinput::VirtualDevice, uinput::VirtualDeviceBuilder, AttributeSet, EventType, InputEvent, Key};
    use std::sync::Mutex;

    static KEYBOARD: Mutex<Option<VirtualDevice>> = Mutex::new(None);

    fn create() -> std::io::Result<VirtualDevice> {
        let mut keys = AttributeSet::<Key>::new();
        keys.insert(Key::KEY_LEFTSHIFT);
        keys.insert(Key::KEY_INSERT);
        VirtualDeviceBuilder::new()?.name("Vagoo virtual keyboard").with_keys(&keys)?.build()
    }

    /// Creates the uinput device ahead of time: the compositor needs a moment to pick it up.
    pub fn can_paste() -> bool {
        let Ok(mut k) = KEYBOARD.lock() else { return false };
        if k.is_none() {
            match create() {
                Ok(device) => {
                    *k = Some(device);
                    sleep(300);
                }
                Err(e) => eprintln!("uinput unavailable: {e}"),
            }
        }
        k.is_some()
    }

    /// Shift+Insert is layout independent and also works in terminals.
    pub fn send_paste() -> Result<(), String> {
        if !can_paste() {
            return Err("دسترسی به uinput وجود ندارد.".into());
        }
        let mut guard = KEYBOARD.lock().map_err(|_| "keyboard lock".to_string())?;
        let device = guard.as_mut().ok_or("no keyboard")?;
        let mut emit = |key: Key, value: i32| {
            let r = device.emit(&[InputEvent::new(EventType::KEY, key.code(), value)]);
            sleep(12);
            r.map_err(|e| format!("ارسال کلید ناموفق بود: {e}"))
        };
        emit(Key::KEY_LEFTSHIFT, 1)?;
        emit(Key::KEY_INSERT, 1)?;
        emit(Key::KEY_INSERT, 0)?;
        emit(Key::KEY_LEFTSHIFT, 0)
    }

    pub fn type_text(_text: &str) -> Result<(), String> {
        Err("تایپ مستقیم فقط روی ویندوز است.".into())
    }
}

pub fn prepare() {
    let _ = os::can_paste();
}

pub fn keyboard_ready() -> bool {
    os::can_paste()
}

fn set_for_paste(text: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        use arboard::{LinuxClipboardKind, SetExtLinux};
        let _ = with_clipboard(|c| c.set().clipboard(LinuxClipboardKind::Primary).text(text.to_string()));
    }
    copy(text)
}

/// Returns Ok(()) when inserted; Err carries a user-facing explanation (text stays in the clipboard).
pub fn insert(text: &str, mode: &str) -> Result<(), String> {
    if cfg!(windows) && mode == "type" {
        return os::type_text(text).or_else(|e| {
            copy(text)?;
            Err(format!("{e} متن در کلیپ‌بورد است."))
        });
    }
    let previous = with_clipboard(|c| c.get_text()).ok();
    set_for_paste(text)?;
    sleep(120);
    if let Err(e) = os::send_paste() {
        return Err(format!("{e} متن در کلیپ‌بورد است؛ با Ctrl+V بچسبانید."));
    }
    // Give the target application time to read the clipboard before restoring it.
    if let Some(previous) = previous {
        sleep(900);
        let _ = set_for_paste(&previous);
    }
    Ok(())
}
