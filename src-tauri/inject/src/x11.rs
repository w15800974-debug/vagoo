//! Minimal X11 pieces: a selection owner that knows when it has been read, XTEST paste, and the
//! "never focus me" window property.
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, KeyButMask, PropMode, SelectionNotifyEvent,
    SelectionRequestEvent, Window, WindowClass, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::{self, ConnectionExt as _};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        TIMESTAMP,
        UTF8_STRING,
        TEXT,
        TEXT_PLAIN: b"text/plain",
        TEXT_PLAIN_UTF8: b"text/plain;charset=utf-8",
        VAGOO_TIME,
        WM_PROTOCOLS,
        WM_TAKE_FOCUS,
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn connect() -> Result<(RustConnection, usize, Atoms)> {
    let (conn, screen) = x11rb::connect(None)?;
    let atoms = Atoms::new(&conn)?.reply()?;
    Ok((conn, screen, atoms))
}

/// Owns CLIPBOARD and PRIMARY with the dictated text and counts how often the text is read.
pub(crate) struct Offer {
    conn: RustConnection,
    atoms: Atoms,
    window: Window,
    time: u32,
    text: Vec<u8>,
    reads: u32,
    last_activity: Instant,
    lost: bool,
}

impl Offer {
    pub fn new(text: &str) -> Result<Self> {
        let (conn, screen, atoms) = connect()?;
        let window = conn.generate_id()?;
        let root = conn.setup().roots[screen].root;
        conn.create_window(
            0,
            window,
            root,
            -10,
            -10,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?;
        // ICCCM: ownership needs a real server timestamp, obtained from a property change.
        conn.change_property8(PropMode::APPEND, window, atoms.VAGOO_TIME, AtomEnum::STRING, &[])?;
        conn.flush()?;
        let time = loop {
            if let Event::PropertyNotify(e) = conn.wait_for_event()? {
                break e.time;
            }
        };
        let mut offer = Self {
            conn,
            atoms,
            window,
            time,
            text: text.as_bytes().to_vec(),
            reads: 0,
            last_activity: Instant::now(),
            lost: false,
        };
        if offer.text.len() + 64 > offer.conn.maximum_request_bytes() {
            return Err("text too long for the clipboard".into());
        }
        offer.own()?;
        Ok(offer)
    }

    fn own(&mut self) -> Result<()> {
        for selection in [self.atoms.CLIPBOARD, AtomEnum::PRIMARY.into()] {
            self.conn.set_selection_owner(self.window, selection, self.time)?;
        }
        if self.conn.get_selection_owner(self.atoms.CLIPBOARD)?.reply()?.owner != self.window {
            return Err("could not take the clipboard".into());
        }
        Ok(())
    }

    /// Serves every queued request; returns after a short nap.
    fn serve(&mut self) -> Result<()> {
        while let Some(event) = self.conn.poll_for_event()? {
            match event {
                Event::SelectionRequest(request) => self.answer(request)?,
                Event::SelectionClear(e) if e.selection == self.atoms.CLIPBOARD => self.lost = true,
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(5));
        Ok(())
    }

    fn answer(&mut self, r: SelectionRequestEvent) -> Result<()> {
        let a = self.atoms;
        // Obsolete clients pass no property and expect the target to be used.
        let property = if r.property == x11rb::NONE { r.target } else { r.property };
        let text_types = [a.UTF8_STRING, a.TEXT_PLAIN_UTF8, a.TEXT_PLAIN, a.TEXT, AtomEnum::STRING.into()];
        let ok = if r.target == a.TARGETS {
            let mut list = vec![a.TARGETS, a.TIMESTAMP];
            list.extend(text_types);
            self.conn.change_property32(PropMode::REPLACE, r.requestor, property, AtomEnum::ATOM, &list)?;
            true
        } else if r.target == a.TIMESTAMP {
            self.conn.change_property32(PropMode::REPLACE, r.requestor, property, AtomEnum::INTEGER, &[self.time])?;
            true
        } else if text_types.contains(&r.target) {
            let kind = if r.target == a.TEXT { a.UTF8_STRING } else { r.target };
            self.conn.change_property8(PropMode::REPLACE, r.requestor, property, kind, &self.text)?;
            self.reads += 1;
            true
        } else {
            false
        };
        self.last_activity = Instant::now();
        let notify = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: r.time,
            requestor: r.requestor,
            selection: r.selection,
            target: r.target,
            property: if ok { property } else { x11rb::NONE },
        };
        self.conn.send_event(false, r.requestor, EventMask::NO_EVENT, notify)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Waits until early readers are done. Re-takes the clipboard once if one of them grabbed it.
    pub fn settle(&mut self) -> Result<()> {
        let start = Instant::now();
        self.last_activity = start;
        while start.elapsed() < Duration::from_millis(900)
            && (start.elapsed() < Duration::from_millis(200) || self.last_activity.elapsed() < Duration::from_millis(150))
        {
            self.serve()?;
        }
        if self.lost {
            self.lost = false;
            self.own()?;
        }
        Ok(())
    }

    pub fn reads(&self) -> u32 {
        self.reads
    }

    pub fn lost(&self) -> bool {
        self.lost
    }

    /// True once the text was read after `mark`; keeps serving until the reader is quiet.
    pub fn wait_for_read(&mut self, mark: u32, limit: Duration) -> Result<bool> {
        let start = Instant::now();
        while self.reads == mark {
            if start.elapsed() > limit {
                return Ok(false);
            }
            self.serve()?;
        }
        let read = Instant::now();
        while self.last_activity.elapsed() < Duration::from_millis(400) && read.elapsed() < Duration::from_secs(2) {
            self.serve()?;
        }
        Ok(true)
    }
}

pub(crate) enum PasteError {
    ModifiersHeld,
    Unavailable(#[allow(dead_code)] String),
}

fn unavailable(e: impl std::fmt::Display) -> PasteError {
    PasteError::Unavailable(e.to_string())
}

pub(crate) fn has_xtest() -> bool {
    connect().is_ok_and(|(conn, ..)| matches!(conn.extension_information(xtest::X11_EXTENSION_NAME), Ok(Some(_))))
}

/// Shift+Insert through the X server (real X11 sessions; no special permissions needed).
pub(crate) fn xtest_paste() -> std::result::Result<(), PasteError> {
    const SHIFT_L: u32 = 0xffe1;
    const INSERT: u32 = 0xff63;
    let (conn, screen, _) = connect().map_err(unavailable)?;
    conn.xtest_get_version(2, 2).map_err(unavailable)?.reply().map_err(unavailable)?;
    let root = conn.setup().roots[screen].root;

    // Wait until the shortcut is released so it cannot combine with our keystroke.
    let held = u16::from(KeyButMask::SHIFT | KeyButMask::CONTROL | KeyButMask::MOD1 | KeyButMask::MOD4);
    let start = Instant::now();
    loop {
        let pointer = conn.query_pointer(root).map_err(unavailable)?.reply().map_err(unavailable)?;
        if u16::from(pointer.mask) & held == 0 {
            break;
        }
        if start.elapsed() > Duration::from_secs(3) {
            return Err(PasteError::ModifiersHeld);
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    let (min, max) = (conn.setup().min_keycode, conn.setup().max_keycode);
    let map = conn.get_keyboard_mapping(min, max - min + 1).map_err(unavailable)?.reply().map_err(unavailable)?;
    let per = usize::from(map.keysyms_per_keycode).max(1);
    let code = |sym: u32| {
        map.keysyms.chunks(per).position(|c| c.contains(&sym)).map(|i| min + i as u8).ok_or_else(|| unavailable("no keycode"))
    };
    let (shift, insert) = (code(SHIFT_L)?, code(INSERT)?);
    for (kind, key) in [(KEY_PRESS_EVENT, shift), (KEY_PRESS_EVENT, insert), (KEY_RELEASE_EVENT, insert), (KEY_RELEASE_EVENT, shift)] {
        conn.xtest_fake_input(kind, key, x11rb::CURRENT_TIME, x11rb::NONE, 0, 0, 0).map_err(unavailable)?;
        conn.flush().map_err(unavailable)?;
        std::thread::sleep(Duration::from_millis(12));
    }
    Ok(())
}

/// Removes WM_TAKE_FOCUS so that, together with "input = false", the window manager never moves the
/// keyboard focus to this window, not even when it is clicked.
pub fn never_focus(window: u32) {
    let run = || -> Result<()> {
        let (conn, _, a) = connect()?;
        let reply = conn.get_property(false, window, a.WM_PROTOCOLS, AtomEnum::ATOM, 0, 64)?.reply()?;
        let keep: Vec<u32> = reply.value32().map(|v| v.filter(|&p| p != a.WM_TAKE_FOCUS).collect()).unwrap_or_default();
        conn.change_property32(PropMode::REPLACE, window, a.WM_PROTOCOLS, AtomEnum::ATOM, &keep)?;
        conn.sync()?;
        Ok(())
    };
    if let Err(e) = run() {
        eprintln!("could not mark window as never-focused: {e}");
    }
}
