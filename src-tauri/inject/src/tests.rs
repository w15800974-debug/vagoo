//! End-to-end tests against real windows of other processes. They take over the keyboard and the
//! clipboard, so they are ignored by default:
//!   Linux:   xvfb-run -a dbus-run-session -- sh -c 'openbox & sleep 1; cargo test -p vagoo-inject -- --ignored --test-threads=1'
//!   Windows: cargo test -p vagoo-inject -- --ignored --test-threads=1
use super::*;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Persian with a half-space, mixed Latin words, digits, punctuation, emoji and several lines.
const SAMPLE: &str = "سلام، امروز می‌خوام پروژه رو روی GitHub، deploy کنم.\nSecond line: \"quotes\" & 100% ۱۲۳\n\nخط آخر 🚀";
const PREVIOUS: &str = "what the user had copied before";

struct Target {
    child: Child,
    output: PathBuf,
}

impl Target {
    fn text(&self) -> String {
        std::fs::read_to_string(&self.output).unwrap_or_default().trim_start_matches('\u{feff}').replace("\r\n", "\n")
    }

    fn wait_for(&self, expected: &str) {
        let start = Instant::now();
        while self.text() != expected && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(self.text(), expected);
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.output);
    }
}

fn temp(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("vagoo-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

/// Waits for the file the target creates once its window is up and focused.
fn ready(child: Child, output: PathBuf) -> Target {
    let target = Target { child, output };
    let start = Instant::now();
    while !target.output.exists() {
        assert!(start.elapsed() < Duration::from_secs(60), "target window did not appear");
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(1000));
    target
}

#[cfg(target_os = "linux")]
fn gtk_target(name: &str, editable: bool) -> Target {
    const SCRIPT: &str = r#"
import sys, gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, GLib
out, editable = sys.argv[1], sys.argv[2] == '1'
win = Gtk.Window(title='vagoo test target'); win.set_default_size(500, 300)
def save(text):
    open(out, 'w', encoding='utf-8').write(text)
if editable:
    view = Gtk.TextView(); buf = view.get_buffer()
    buf.connect('changed', lambda b: save(b.get_text(b.get_start_iter(), b.get_end_iter(), True)))
    win.add(view)
else:
    win.add(Gtk.Button(label='no text field here'))
win.show_all(); win.present()
GLib.timeout_add(700, lambda: save(''))
Gtk.main()
"#;
    let output = temp(name);
    let child = Command::new("python3")
        .args(["-c", SCRIPT])
        .arg(&output)
        .arg(if editable { "1" } else { "0" })
        .env("GDK_BACKEND", "x11")
        .spawn()
        .expect("python3 with GTK 3 is required");
    ready(child, output)
}

#[cfg(windows)]
fn win_target(name: &str, editable: bool) -> Target {
    let output = temp(name);
    let control = if editable {
        "$c = New-Object Windows.Forms.TextBox; $c.Multiline = $true; $c.AcceptsReturn = $true; $c.MaxLength = 0; \
         $c.add_TextChanged({ [IO.File]::WriteAllText($out, $c.Text) });"
    } else {
        "$c = New-Object Windows.Forms.Button; $c.Text = 'no text field here';"
    };
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; $out = '{}'; \
         $f = New-Object Windows.Forms.Form; $f.Text = 'vagoo test target'; $f.TopMost = $true; {control} \
         $c.Dock = 'Fill'; $f.Controls.Add($c); \
         $f.add_Shown({{ $f.WindowState = 'Minimized'; $f.WindowState = 'Normal'; $f.Activate(); $c.Focus(); [IO.File]::WriteAllText($out, '') }}); \
         [Windows.Forms.Application]::Run($f)",
        output.display()
    );
    let child = Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", &script])
        .spawn()
        .expect("powershell");
    ready(child, output)
}

fn text_target(name: &str) -> Target {
    #[cfg(windows)]
    return win_target(name, true);
    #[cfg(target_os = "linux")]
    return gtk_target(name, true);
}

fn clipboard_text() -> String {
    with_clipboard(|c| c.get_text()).unwrap_or_default().replace("\r\n", "\n")
}

#[test]
#[ignore]
fn pastes_mixed_multiline_text_repeatedly_and_restores_the_clipboard() {
    let target = text_target("paste");
    copy(PREVIOUS).unwrap();
    note_trigger();
    insert(SAMPLE, Method::Paste).unwrap();
    target.wait_for(SAMPLE);
    assert_eq!(clipboard_text(), PREVIOUS);

    let mut expected = SAMPLE.to_string();
    for i in 0..5 {
        let more = format!(" [{i} تست]");
        insert(&more, Method::Paste).unwrap();
        expected.push_str(&more);
    }
    target.wait_for(&expected);
    assert_eq!(clipboard_text(), PREVIOUS);
}

#[test]
#[ignore]
fn pastes_long_text() {
    let target = text_target("long");
    let long = "این یک متن بلند است with some English. ".repeat(2000);
    insert(&long, Method::Paste).unwrap();
    target.wait_for(&long);
}

#[test]
#[ignore]
fn restores_a_copied_image() {
    let _target = text_target("image");
    let pixels: Vec<u8> = (0..64u8).collect();
    with_clipboard(|c| c.set_image(arboard::ImageData { width: 4, height: 4, bytes: pixels.clone().into() })).unwrap();
    insert("متن", Method::Paste).unwrap();
    let image = with_clipboard(|c| c.get_image()).unwrap();
    assert_eq!((image.width, image.height), (4, 4));
}

#[test]
#[ignore]
fn keeps_the_text_in_the_clipboard_when_nothing_accepts_it() {
    #[cfg(windows)]
    let _target = win_target("noedit", false);
    #[cfg(target_os = "linux")]
    let _target = gtk_target("noedit", false);
    copy(PREVIOUS).unwrap();
    let error = insert(SAMPLE, Method::Paste).unwrap_err();
    assert!(error.contains("کلیپ‌بورد"), "{error}");
    assert_eq!(clipboard_text(), SAMPLE);
}

#[cfg(windows)]
#[test]
#[ignore]
fn types_unicode_without_touching_the_clipboard() {
    let target = text_target("type");
    copy(PREVIOUS).unwrap();
    insert(SAMPLE, Method::Type).unwrap();
    target.wait_for(SAMPLE);
    assert_eq!(clipboard_text(), PREVIOUS);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn pastes_into_a_terminal() {
    let output = temp("term");
    let child = Command::new("xterm")
        .args(["-u8", "-e", "sh", "-c"])
        .arg(format!("stty -echo; : > {0}; exec cat >> {0}", output.display()))
        .env("LANG", "C.UTF-8")
        .env("LC_ALL", "C.UTF-8")
        .spawn()
        .expect("xterm is required");
    let target = ready(child, output);
    copy(PREVIOUS).unwrap();
    let line = format!("{SAMPLE}\n"); // cat only sees complete lines
    insert(&line, Method::Paste).unwrap();
    target.wait_for(&line);
    assert_eq!(clipboard_text(), PREVIOUS);
}
