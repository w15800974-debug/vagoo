//! Delivers dictated text into the focused window of another application.
//!
//! The contract of [`insert`]:
//! * `Ok(())`  – the target application actually read the text (or it was typed); the user's
//!   previous clipboard is put back.
//! * `Err(msg)` – delivery could not be done or confirmed; the text **stays in the clipboard**
//!   and `msg` is a user-facing explanation.

use arboard::Clipboard;
use std::path::PathBuf;
use std::sync::Mutex;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(target_os = "linux")]
pub use x11::never_focus;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    /// Clipboard + paste shortcut (independent of the keyboard layout).
    Paste,
    /// Unicode keystrokes; Windows only, other systems paste.
    Type,
}

pub(crate) enum Delivered {
    /// `restore` is false when somebody else took the clipboard in the meantime.
    Pasted { restore: bool },
    #[cfg_attr(not(windows), allow(dead_code))]
    Typed,
}

/// Keeps the temporary clipboard owner alive until the clipboard has been handed over again;
/// otherwise a clipboard manager (Mutter has one) sees it vanish and re-publishes the dictation.
pub(crate) type Hold = Option<Box<dyn std::any::Any>>;

/// On X11 the clipboard owner must stay alive, so one instance lives as long as the app.
static CLIPBOARD: Mutex<Option<Clipboard>> = Mutex::new(None);
/// Two insertions must never interleave.
static INSERTING: Mutex<()> = Mutex::new(());

fn with_clipboard<T>(f: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
    let mut guard = CLIPBOARD.lock().unwrap_or_else(|p| p.into_inner());
    if guard.is_none() {
        *guard = Some(Clipboard::new().map_err(|e| format!("کلیپ‌بورد در دسترس نیست: {e}"))?);
    }
    f(guard.as_mut().expect("clipboard initialised")).map_err(|e| format!("خطای کلیپ‌بورد: {e}"))
}

pub fn copy(text: &str) -> Result<(), String> {
    with_clipboard(|c| c.set_text(text.to_string()))
}

/// What the user had in the clipboard before we borrowed it.
enum Content {
    Files(Vec<PathBuf>),
    Text { plain: String, html: Option<String> },
    Image(arboard::ImageData<'static>),
}

struct Previous {
    clipboard: Option<Content>,
    #[cfg(target_os = "linux")]
    primary: Option<String>,
}

fn non_empty<T>(r: Result<T, arboard::Error>, empty: impl Fn(&T) -> bool) -> Option<T> {
    r.ok().filter(|v| !empty(v))
}

fn save_clipboard() -> Previous {
    let clipboard = with_clipboard(|c| {
        Ok(if let Some(files) = non_empty(c.get().file_list(), Vec::is_empty) {
            Some(Content::Files(files))
        } else if let Some(plain) = non_empty(c.get().text(), String::is_empty) {
            let html = non_empty(c.get().html(), String::is_empty);
            Some(Content::Text { plain, html })
        } else {
            c.get().image().ok().map(Content::Image)
        })
    })
    .ok()
    .flatten();
    Previous {
        clipboard,
        #[cfg(target_os = "linux")]
        primary: {
            use arboard::{GetExtLinux, LinuxClipboardKind};
            with_clipboard(|c| c.get().clipboard(LinuxClipboardKind::Primary).text()).ok().filter(|t| !t.is_empty())
        },
    }
}

/// Restored content is kept out of clipboard histories: it was there before (or was a secret).
fn setter(c: &mut Clipboard) -> arboard::Set<'_> {
    #[cfg(windows)]
    {
        use arboard::SetExtWindows;
        c.set().exclude_from_history()
    }
    #[cfg(target_os = "linux")]
    {
        use arboard::SetExtLinux;
        c.set().exclude_from_history()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        c.set()
    }
}

/// `text` remains when there was nothing (or nothing we understand) to bring back.
fn restore_clipboard(previous: Previous, text: &str) {
    let restored = match previous.clipboard {
        Some(Content::Files(files)) => with_clipboard(|c| setter(c).file_list(&files)),
        Some(Content::Text { plain, html: Some(html) }) => with_clipboard(|c| setter(c).html(html, Some(plain))),
        Some(Content::Text { plain, html: None }) => with_clipboard(|c| setter(c).text(plain)),
        Some(Content::Image(image)) => with_clipboard(|c| setter(c).image(image)),
        None => copy(text),
    };
    if restored.is_err() {
        let _ = copy(text);
    }
    #[cfg(target_os = "linux")]
    if let Some(primary) = previous.primary {
        use arboard::{LinuxClipboardKind, SetExtLinux};
        let _ = with_clipboard(|c| c.set().clipboard(LinuxClipboardKind::Primary).text(primary));
    }
}

fn finish(text: &str, previous: Previous, outcome: Result<Delivered, String>) -> Result<(), String> {
    match outcome {
        Ok(Delivered::Pasted { restore: true }) => {
            restore_clipboard(previous, text);
            Ok(())
        }
        Ok(_) => Ok(()),
        Err(reason) => Err(match copy(text) {
            Ok(()) => format!("{reason} متن در کلیپ‌بورد است؛ خودتان بچسبانید."),
            Err(e) => format!("{reason} {e} متن در تاریخچه‌ی واگو محفوظ است."),
        }),
    }
}

fn release(hold: Hold) {
    if hold.is_some() {
        // Let the clipboard manager notice the new owner before the old one disappears.
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

/// Inserts `text` into whatever window currently has keyboard focus. Blocks for up to a few seconds.
pub fn insert(text: &str, method: Method) -> Result<(), String> {
    let _serial = INSERTING.lock().unwrap_or_else(|p| p.into_inner());
    // Typing never touches the clipboard.
    let previous = if cfg!(windows) && method == Method::Type {
        Previous {
            clipboard: None,
            #[cfg(target_os = "linux")]
            primary: None,
        }
    } else {
        save_clipboard()
    };
    let mut hold = None;
    let outcome = os::deliver(text, method, &mut hold);
    let result = finish(text, previous, outcome);
    release(hold);
    result
}

/// Same as [`insert`] but with a caller-supplied paste keystroke (used to test under Mutter,
/// where keys are injected through the compositor instead of uinput).
#[cfg(target_os = "linux")]
#[doc(hidden)]
pub fn insert_with(text: &str, send: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let _serial = INSERTING.lock().unwrap_or_else(|p| p.into_inner());
    let previous = save_clipboard();
    let mut hold = None;
    let outcome = os::deliver_with(text, send, &mut hold);
    let result = finish(text, previous, outcome);
    release(hold);
    result
}

/// Creates input devices ahead of time (the compositor needs a moment to notice them).
pub fn prepare() {
    os::prepare();
}

/// Whether a paste keystroke can be produced on this system.
pub fn keyboard_ready() -> bool {
    os::keyboard_ready()
}

/// Call when the user starts or stops a recording: remembers the target window (Windows) and
/// when the shortcut was pressed (Linux).
pub fn note_trigger() {
    os::note_trigger();
}
