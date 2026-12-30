//! Windows delivery. The text is offered with *delayed rendering*, so Windows tells us the moment the
//! target application really reads it; only then is the previous clipboard restored.
use crate::{Delivered, Hold, Method};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CF_UNICODE: u32 = 13;

/// The window the user was in when the shortcut was pressed.
static TARGET: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static OFFERED: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    static READS: Cell<u32> = const { Cell::new(0) };
    static LOST: Cell<bool> = const { Cell::new(false) };
}

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// ---------------------------------------------------------------- target window

fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 128];
    let n = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..n.max(0) as usize])
}

fn process_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

/// A window of another application that can reasonably receive text.
fn is_target(window: HWND) -> bool {
    !window.is_null()
        && unsafe { IsWindow(window) != 0 && IsWindowVisible(window) != 0 }
        && process_of(window) != unsafe { GetCurrentProcessId() }
        && !["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow"]
            .contains(&class_name(window).as_str())
}

pub(crate) fn note_trigger() {
    let window = unsafe { GetForegroundWindow() };
    if is_target(window) {
        TARGET.store(window as isize, Ordering::SeqCst);
    }
}

/// The focused application; if focus ended up on us or the taskbar, go back to where the user was.
fn focus_target() -> Result<HWND, String> {
    let current = unsafe { GetForegroundWindow() };
    if is_target(current) {
        return Ok(current);
    }
    let saved = TARGET.load(Ordering::SeqCst) as HWND;
    if is_target(saved) {
        unsafe { SetForegroundWindow(saved) };
        sleep(150);
        if unsafe { GetForegroundWindow() } == saved {
            return Ok(saved);
        }
    }
    Err("پنجره‌ی مقصدی فعال نبود.".into())
}

fn is_elevated(process: HANDLE) -> Option<bool> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut size = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        CloseHandle(token);
        (ok != 0).then_some(elevation.TokenIsElevated != 0)
    }
}

/// Windows silently drops input sent to a more privileged window (UIPI), so check beforehand.
fn check_privilege(window: HWND) -> Result<(), String> {
    if is_elevated(unsafe { GetCurrentProcess() }) != Some(false) {
        return Ok(());
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_of(window)) };
    if process.is_null() {
        return Ok(());
    }
    // Not being allowed to look at the token also means it is above us.
    let elevated = is_elevated(process).unwrap_or(true);
    unsafe { CloseHandle(process) };
    if elevated {
        Err("پنجره‌ی مقصد با دسترسی Administrator اجرا شده و ویندوز اجازه‌ی درج نمی‌دهد.".into())
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------- keyboard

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
        Err("ویندوز اجازه‌ی ارسال کلید نداد.".into())
    }
}

/// Wait until the user releases the shortcut so it cannot combine with our input.
fn wait_modifiers() -> Result<(), String> {
    for _ in 0..150 {
        let down = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .iter()
            .any(|&k| unsafe { GetAsyncKeyState(k as i32) } < 0);
        if !down {
            return Ok(());
        }
        sleep(20);
    }
    Err("کلیدهای Ctrl/Alt/Shift/Win هنوز پایین بودند.".into())
}

fn tap(modifier: u16, key: u16, extended: bool) -> Result<(), String> {
    let scan = |vk: u16| unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as u16;
    let flags = if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
    send(&[
        input(modifier, scan(modifier), 0),
        input(key, scan(key), flags),
        input(key, scan(key), flags | KEYEVENTF_KEYUP),
        input(modifier, scan(modifier), KEYEVENTF_KEYUP),
    ])
}

fn send_paste(window: HWND) -> Result<(), String> {
    // Git Bash (mintty) and PuTTY use Shift+Insert. Everything else takes Ctrl+V; the virtual-key
    // code keeps it working with the Persian layout.
    if ["mintty", "PuTTY", "KiTTY"].contains(&class_name(window).as_str()) {
        tap(VK_SHIFT, VK_INSERT, true)
    } else {
        tap(VK_CONTROL, 0x56, false)
    }
}

/// KEYEVENTF_UNICODE is independent of the active keyboard layout.
fn type_text(text: &str) -> Result<(), String> {
    let mut batch = Vec::new();
    for unit in text.replace("\r\n", "\n").encode_utf16() {
        if unit == u16::from(b'\n') {
            send(&batch)?;
            batch.clear();
            // Shift+Enter: a new line without "sending" the message in chat apps.
            tap(VK_SHIFT, VK_RETURN, false)?;
            sleep(15);
            continue;
        }
        batch.push(input(0, unit, KEYEVENTF_UNICODE));
        batch.push(input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        let high_surrogate = (0xD800..0xDC00).contains(&unit);
        if batch.len() >= 32 && !high_surrogate {
            send(&batch)?;
            batch.clear();
            sleep(10);
        }
    }
    if batch.is_empty() {
        Ok(())
    } else {
        send(&batch)
    }
}

// ---------------------------------------------------------------- delayed-rendering clipboard

unsafe fn set_global(format: u32, data: &[u8]) {
    let memory = GlobalAlloc(GMEM_MOVEABLE, data.len());
    if memory.is_null() {
        return;
    }
    let target = GlobalLock(memory) as *mut u8;
    if target.is_null() {
        GlobalFree(memory);
        return;
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
    GlobalUnlock(memory);
    if SetClipboardData(format, memory as HANDLE).is_null() {
        GlobalFree(memory);
    }
}

unsafe fn render() {
    OFFERED.with_borrow(|text| {
        let bytes = std::slice::from_raw_parts(text.as_ptr().cast::<u8>(), text.len() * 2);
        set_global(CF_UNICODE, bytes);
    });
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_RENDERFORMAT if w as u32 == CF_UNICODE => {
            render();
            READS.set(READS.get() + 1);
            0
        }
        WM_RENDERALLFORMATS => {
            if OpenClipboard(window) != 0 {
                if GetClipboardOwner() == window {
                    render();
                }
                CloseClipboard();
            }
            0
        }
        WM_DESTROYCLIPBOARD => {
            LOST.set(true);
            0
        }
        _ => DefWindowProcW(window, message, w, l),
    }
}

/// An invisible message-only window that owns the clipboard while we paste.
struct Owner(HWND);

impl Owner {
    fn new() -> Result<Self, String> {
        let class = wide("VagooClipboardOwner");
        unsafe {
            let instance = GetModuleHandleW(null());
            let mut info: WNDCLASSW = std::mem::zeroed();
            info.lpfnWndProc = Some(window_proc);
            info.hInstance = instance;
            info.lpszClassName = class.as_ptr();
            RegisterClassW(&info); // fails harmlessly when already registered
            let window = CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), instance, null());
            if window.is_null() {
                return Err("کلیپ‌بورد در دسترس نیست.".into());
            }
            Ok(Self(window))
        }
    }

    fn offer(&self) -> Result<(), String> {
        for _ in 0..50 {
            // Another program may be holding the clipboard for a moment.
            if unsafe { OpenClipboard(self.0) } != 0 {
                unsafe {
                    EmptyClipboard();
                    SetClipboardData(CF_UNICODE, null_mut());
                    // Keep the temporary copy out of clipboard history, cloud sync and monitors.
                    for name in [
                        "ExcludeClipboardContentFromMonitorProcessing",
                        "CanIncludeInClipboardHistory",
                        "CanUploadToCloudClipboard",
                    ] {
                        let format = RegisterClipboardFormatW(wide(name).as_ptr());
                        set_global(format, &0u32.to_le_bytes());
                    }
                    CloseClipboard();
                }
                LOST.set(false);
                return Ok(());
            }
            sleep(20);
        }
        Err("برنامه‌ی دیگری کلیپ‌بورد را قفل کرده است.".into())
    }

    /// Dispatches window messages (including render requests) for a moment.
    fn pump(&self) {
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
        sleep(5);
    }

    fn pump_for(&self, time: Duration) {
        let start = Instant::now();
        while start.elapsed() < time {
            self.pump();
        }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // Renders any still-pending data first (WM_RENDERALLFORMATS).
        unsafe { DestroyWindow(self.0) };
    }
}

/// Returns after the target has read the text (or with an explanation when it did not).
fn paste(text: &str, window: HWND) -> Result<Delivered, String> {
    // Before offering: nothing may be pending between the offer and the keystroke.
    wait_modifiers()?;
    let crlf = text.replace("\r\n", "\n").replace('\n', "\r\n");
    OFFERED.set(wide(&crlf));
    READS.set(0);
    let owner = Owner::new()?;
    owner.offer()?;
    owner.pump_for(Duration::from_millis(150));
    if READS.get() > 0 {
        // A clipboard monitor read it at once; offer again so that the paste can be observed.
        owner.offer()?;
        owner.pump_for(Duration::from_millis(100));
    }
    let mark = READS.get();
    send_paste(window)?;
    let start = Instant::now();
    while READS.get() == mark {
        if start.elapsed() > Duration::from_secs(3) {
            return Err("درج تأیید نشد (شاید مکان‌نما در کادر متن نبود).".into());
        }
        owner.pump();
    }
    owner.pump_for(Duration::from_millis(400));
    Ok(Delivered::Pasted { restore: !LOST.get() })
}

pub(crate) fn deliver(text: &str, method: Method, _hold: &mut Hold) -> Result<Delivered, String> {
    let window = focus_target()?;
    check_privilege(window)?;
    match method {
        Method::Paste => paste(text, window),
        Method::Type => {
            wait_modifiers()?;
            type_text(text)?;
            Ok(Delivered::Typed)
        }
    }
}

pub(crate) fn prepare() {}

pub(crate) fn keyboard_ready() -> bool {
    true
}
