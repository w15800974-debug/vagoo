//! Linux delivery: the text is offered through the X11 (XWayland) selections, which GNOME mirrors to
//! Wayland applications, and Shift+Insert is sent with XTEST (X11 session) or uinput (Wayland).
use crate::{x11, Delivered, Hold, Method};
use evdev::{uinput::VirtualDevice, uinput::VirtualDeviceBuilder, AttributeSet, EventType, InputEvent, Key};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static KEYBOARD: Mutex<Option<VirtualDevice>> = Mutex::new(None);
static TRIGGERED: Mutex<Option<Instant>> = Mutex::new(None);

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t.eq_ignore_ascii_case("wayland"))
}

fn create() -> std::io::Result<VirtualDevice> {
    // A full set of keys makes udev/libinput classify the device as a real keyboard.
    let mut keys = AttributeSet::<Key>::new();
    for code in Key::KEY_ESC.code()..=Key::KEY_COMPOSE.code() {
        keys.insert(Key::new(code));
    }
    VirtualDeviceBuilder::new()?.name("Vagoo virtual keyboard").with_keys(&keys)?.build()
}

/// The device, created on first use.
fn keyboard() -> std::sync::MutexGuard<'static, Option<VirtualDevice>> {
    let mut k = KEYBOARD.lock().unwrap_or_else(|p| p.into_inner());
    if k.is_none() {
        match create() {
            Ok(device) => {
                *k = Some(device);
                sleep(400);
            }
            Err(e) => eprintln!("uinput unavailable: {e}"),
        }
    }
    k
}

fn uinput_paste() -> Result<(), String> {
    let mut guard = keyboard();
    let device = guard
        .as_mut()
        .ok_or("دسترسی به کیبورد مجازی (uinput) وجود ندارد؛ یک بار سیستم را راه‌اندازی مجدد کنید.")?;
    let mut result = Ok(());
    // Releases are always sent, even after a failure, so no key can stay stuck.
    for (key, value) in [(Key::KEY_LEFTSHIFT, 1), (Key::KEY_INSERT, 1), (Key::KEY_INSERT, 0), (Key::KEY_LEFTSHIFT, 0)] {
        if let Err(e) = device.emit(&[InputEvent::new(EventType::KEY, key.code(), value)]) {
            result = Err(format!("ارسال کلید ناموفق بود: {e}."));
        }
        sleep(12);
    }
    if result.is_err() {
        *guard = None; // recreated next time
    }
    result
}

fn send_paste() -> Result<(), String> {
    if is_wayland() {
        // Wayland hides the keyboard state; give the fingers time to leave the shortcut.
        let since = TRIGGERED.lock().ok().and_then(|t| *t).map(|t| t.elapsed());
        if let Some(wait) = since.and_then(|s| Duration::from_millis(700).checked_sub(s)) {
            std::thread::sleep(wait);
        }
        uinput_paste()
    } else {
        match x11::xtest_paste() {
            Ok(()) => Ok(()),
            Err(x11::PasteError::ModifiersHeld) => Err("کلیدهای Ctrl/Alt/Shift هنوز پایین بودند.".into()),
            Err(x11::PasteError::Unavailable(_)) => uinput_paste(),
        }
    }
}

fn offer_and_paste(offer: &mut x11::Offer, send: impl FnOnce() -> Result<(), String>) -> Result<Delivered, String> {
    let clipboard = |e| format!("خطای کلیپ‌بورد: {e}.");
    // Clipboard managers (and Mutter itself) read as soon as the owner changes; let them finish
    // so that the next read can only come from the paste.
    offer.settle().map_err(clipboard)?;
    let mark = offer.reads();
    send()?;
    if !offer.wait_for_read(mark, Duration::from_secs(3)).map_err(clipboard)? {
        return Err("درج تأیید نشد (شاید مکان‌نما در کادر متن نبود).".into());
    }
    Ok(Delivered::Pasted { restore: !offer.lost() })
}

pub(crate) fn deliver_with(
    text: &str,
    send: impl FnOnce() -> Result<(), String>,
    hold: &mut Hold,
) -> Result<Delivered, String> {
    let mut offer = x11::Offer::new(text).map_err(|e| format!("کلیپ‌بورد در دسترس نیست: {e}."))?;
    let outcome = offer_and_paste(&mut offer, send);
    *hold = Some(Box::new(offer));
    outcome
}

pub(crate) fn deliver(text: &str, _method: Method, hold: &mut Hold) -> Result<Delivered, String> {
    // Create the keyboard before borrowing the clipboard, not in the middle of it.
    if is_wayland() {
        drop(keyboard());
    }
    deliver_with(text, send_paste, hold)
}

pub(crate) fn prepare() {
    if is_wayland() {
        drop(keyboard());
    }
}

pub(crate) fn keyboard_ready() -> bool {
    if !is_wayland() && x11::has_xtest() {
        return true;
    }
    keyboard().is_some()
}

pub(crate) fn note_trigger() {
    if let Ok(mut t) = TRIGGERED.lock() {
        *t = Some(Instant::now());
    }
}
