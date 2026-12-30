//! OS specific bits: the non-focus-stealing pill and the system-wide shortcut.
use tauri::{AppHandle, PhysicalPosition, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[cfg(windows)]
pub fn configure_pill(pill: &WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    if let Ok(hwnd) = pill.hwnd() {
        let hwnd = hwnd.0 as _;
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let add = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | add as isize);
        }
    }
}

#[cfg(target_os = "linux")]
pub fn configure_pill(pill: &WebviewWindow) {
    use gtk::prelude::*;
    if let Ok(w) = pill.gtk_window() {
        w.set_accept_focus(false);
        w.set_focus_on_map(false);
        w.set_keep_above(true);
        w.set_skip_taskbar_hint(true);
        w.set_skip_pager_hint(true);
        w.set_type_hint(gtk::gdk::WindowTypeHint::Utility);
        w.stick();
        // Without this, clicking the pill takes the focus away from the target window.
        w.realize();
        if let Some(Ok(x)) = w.window().map(|g| g.downcast::<gdkx11::X11Window>()) {
            vagoo_inject::never_focus(x.xid() as u32);
        }
    }
}

/// Re-asserts "topmost" without ever activating the window.
pub fn raise_pill(pill: &WebviewWindow) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        if let Ok(hwnd) = pill.hwnd() {
            unsafe {
                SetWindowPos(hwnd.0 as _, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = pill.set_always_on_top(true);
    }
}

/// Bottom-center of the primary monitor, correct under any scale factor (physical pixels).
pub fn place_pill(pill: &WebviewWindow) {
    // X11 setups without a "primary" output report none, so fall back.
    let monitor = pill
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| pill.available_monitors().ok().and_then(|m| m.into_iter().next()));
    if let Some(m) = monitor {
        // The window may not be realized yet (size 0), so derive it from the configured logical size.
        let scale = m.scale_factor();
        let (width, height) = ((360.0 * scale) as i32, (128.0 * scale) as i32);
        let x = m.position().x + (m.size().width as i32 - width) / 2;
        let y = m.position().y + m.size().height as i32 - height - (90.0 * scale) as i32;
        let _ = pill.set_position(PhysicalPosition::new(x, y));
    }
}

#[cfg(target_os = "linux")]
fn is_gnome() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("GNOME"))
}

/// "Ctrl+Alt+Space" → "<Control><Alt>space"
#[cfg(target_os = "linux")]
fn gnome_accel(hotkey: &str) -> String {
    let mut mods = String::new();
    let mut key = String::new();
    for part in hotkey.split('+') {
        match part {
            "Ctrl" => mods.push_str("<Control>"),
            "Alt" => mods.push_str("<Alt>"),
            "Shift" => mods.push_str("<Shift>"),
            "Super" => mods.push_str("<Super>"),
            "Space" => key = "space".into(),
            "PageUp" => key = "Page_Up".into(),
            "PageDown" => key = "Page_Down".into(),
            "`" => key = "grave".into(),
            k if k.len() == 1 => key = k.to_lowercase(),
            k => key = k.to_string(),
        }
    }
    mods + &key
}

#[cfg(target_os = "linux")]
fn gsettings(args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Formats a string as a GVariant single-quoted literal for `gsettings set`.
#[cfg(target_os = "linux")]
fn gvariant_string(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// Builds a shell-safe command line for GNOME custom keybindings.
#[cfg(target_os = "linux")]
fn gnome_command(exe: &std::path::Path) -> String {
    let path = exe.display().to_string();
    if path.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+:@".contains(c)) {
        format!("{path} --toggle")
    } else {
        format!("'{}' --toggle", path.replace('\'', "'\\''"))
    }
}

/// GNOME on Wayland ignores application key grabs, so we own a "custom keybinding" instead.
#[cfg(target_os = "linux")]
fn register_gnome(hotkey: &str) -> Result<(), String> {
    const LIST: &str = "org.gnome.settings-daemon.plugins.media-keys";
    const PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/vagoo/";
    let current = gsettings(&["get", LIST, "custom-keybindings"])?;
    if !current.contains(PATH) {
        let inner = current.trim_start_matches("@as").trim().trim_start_matches('[').trim_end_matches(']').trim();
        let next = if inner.is_empty() { format!("['{PATH}']") } else { format!("[{inner}, '{PATH}']") };
        gsettings(&["set", LIST, "custom-keybindings", &next])?;
    }
    let schema = format!("{LIST}.custom-keybinding:{PATH}");
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let command = gnome_command(&exe);
    gsettings(&["set", &schema, "name", &gvariant_string("Vagoo")])?;
    gsettings(&["set", &schema, "command", &gvariant_string(&command)])?;
    gsettings(&["set", &schema, "binding", &gvariant_string(&gnome_accel(hotkey))])?;
    Ok(())
}

pub fn register_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    #[cfg(target_os = "linux")]
    {
        if is_gnome() {
            return register_gnome(hotkey).map_err(|e| format!("ثبت میانبر در GNOME ناموفق بود: {e}"));
        }
    }
    shortcuts
        .on_shortcut(hotkey, |app, _, event| {
            if event.state == ShortcutState::Pressed {
                crate::session::toggle(app);
            }
        })
        .map_err(|e| format!("این میانبر قابل ثبت نیست (شاید برنامه‌ی دیگری از آن استفاده می‌کند): {e}"))?;
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{gnome_command, gvariant_string};
    use std::path::Path;

    #[test]
    fn formats_gnome_command_and_gvariant_strings() {
        let cmd = gnome_command(Path::new("/usr/bin/vagoo"));
        assert_eq!(cmd, "/usr/bin/vagoo --toggle");
        assert_eq!(gvariant_string(&cmd), "'/usr/bin/vagoo --toggle'");

        let spaced = gnome_command(Path::new("/home/user/My Apps/vagoo"));
        assert_eq!(spaced, "'/home/user/My Apps/vagoo' --toggle");
        assert_eq!(
            gvariant_string(&spaced),
            "'\\'/home/user/My Apps/vagoo\\' --toggle'"
        );

        let quoted = gnome_command(Path::new("/home/user/a'b\\c/vagoo"));
        assert_eq!(quoted, "'/home/user/a'\\''b\\c/vagoo' --toggle");
        assert_eq!(
            gvariant_string(&quoted),
            "'\\'/home/user/a\\'\\\\\\'\\'b\\\\c/vagoo\\' --toggle'"
        );
    }
}
