//! Recording state machine. Lives entirely in Rust so it keeps working while windows are hidden.
use crate::settings::{self, HistoryItem, Settings};
use crate::{audio, cleanup, gemini, platform};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use vagoo_inject as inject;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// idle | recording | processing | done | error
    pub phase: String,
    pub message: String,
    pub committed: String,
    pub interim: String,
    pub raw: String,
    pub text: String,
    pub pinned: bool,
}

#[derive(Default)]
pub struct Inner {
    pub settings: Settings,
    pub history: Vec<HistoryItem>,
    pub status: Status,
    recorder: Option<audio::Recorder>,
    /// Last shortcut / button press, to swallow accidental double triggers.
    toggled: Option<std::time::Instant>,
    /// Increments for every new job so stale timers and tasks become no-ops.
    generation: u64,
    pub drag: Option<(f64, f64)>,
    /// Where the user last dragged the pill.
    pub pill_position: Option<(i32, i32)>,
}

pub struct Shared {
    pub inner: Mutex<Inner>,
    pub settings_path: PathBuf,
    pub history_path: PathBuf,
}

impl Shared {
    pub fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn update(app: &AppHandle, f: impl FnOnce(&mut Status)) {
    let shared = app.state::<Shared>();
    let status = {
        let mut inner = shared.lock();
        f(&mut inner.status);
        inner.status.clone()
    };
    let _ = app.emit("status", status);
}

pub fn show_pill(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(pill) = handle.get_webview_window("pill") {
            if !pill.is_visible().unwrap_or(false) {
                let _ = pill.show();
                // Some window managers choose their own spot when a window is mapped.
                let saved = handle.state::<Shared>().lock().pill_position;
                match saved {
                    Some((x, y)) => {
                        let _ = pill.set_position(tauri::PhysicalPosition::new(x, y));
                    }
                    None => platform::place_pill(&pill),
                }
            }
            platform::raise_pill(&pill);
        }
    });
}

pub fn hide_pill(app: &AppHandle) {
    if let Some(pill) = app.get_webview_window("pill") {
        let _ = pill.hide();
    }
}

fn hide_later(app: &AppHandle, generation: u64, after: Duration) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(after).await;
        let shared = app.state::<Shared>();
        let hide = {
            let inner = shared.lock();
            inner.generation == generation && !inner.status.pinned && inner.status.phase != "recording"
        };
        if hide {
            hide_pill(&app);
        }
    });
}

fn fail(app: &AppHandle, generation: u64, message: String) {
    let shared = app.state::<Shared>();
    {
        let mut inner = shared.lock();
        if inner.generation != generation {
            return;
        }
        inner.recorder = None;
    }
    update(app, |s| {
        s.phase = "error".into();
        s.message = message;
    });
    show_pill(app);
    hide_later(app, generation, Duration::from_secs(8));
}

pub fn toggle(app: &AppHandle) {
    let phase = {
        let shared = app.state::<Shared>();
        let mut inner = shared.lock();
        let now = std::time::Instant::now();
        if inner.toggled.is_some_and(|last| now.duration_since(last) < Duration::from_millis(300)) {
            return;
        }
        inner.toggled = Some(now);
        inner.status.phase.clone()
    };
    inject::note_trigger();
    match phase.as_str() {
        "recording" => stop(app),
        "processing" => {}
        _ => start(app),
    }
}

pub fn stop(app: &AppHandle) {
    let (recording, recorder) = {
        let shared = app.state::<Shared>();
        let mut inner = shared.lock();
        (inner.status.phase == "recording", inner.recorder.take())
    };
    // The recorder is still None while the microphone is opening; the start task then discards it.
    if recording {
        update(app, |s| {
            s.phase = "processing".into();
            s.message = "در حال نهایی‌کردن متن…".into();
        });
        // Dropping flushes the audio and closes the channel, which ends the live stream.
        tauri::async_runtime::spawn_blocking(move || drop(recorder));
    }
}

pub fn cancel(app: &AppHandle) {
    let recorder = {
        let shared = app.state::<Shared>();
        let mut inner = shared.lock();
        inner.generation += 1;
        inner.recorder.take()
    };
    tauri::async_runtime::spawn_blocking(move || drop(recorder));
    update(app, |s| {
        *s = Status { phase: "idle".into(), pinned: s.pinned, ..Default::default() };
    });
    hide_pill(app);
}

pub fn start(app: &AppHandle) {
    let shared = app.state::<Shared>();
    let (settings, generation) = {
        let mut inner = shared.lock();
        if inner.status.phase == "recording" || inner.status.phase == "processing" {
            return;
        }
        inner.generation += 1;
        // Claim the state immediately so a double key press cannot start twice.
        inner.status.phase = "recording".into();
        (inner.settings.clone(), inner.generation)
    };
    if settings.api_key.trim().is_empty() {
        crate::show_main(app);
        return fail(app, generation, "ابتدا Gemini API Key را در برنامه وارد کنید.".into());
    }
    update(app, |s| {
        *s = Status { phase: "recording".into(), message: "در حال شنیدن…".into(), pinned: s.pinned, ..Default::default() };
    });
    show_pill(app);

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<i16>>();
    let (live_tx, live_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<i16>>();
    // Keep a full copy of the audio as a fallback if the live connection fails.
    let samples = Arc::new(Mutex::new(Vec::<i16>::new()));
    let copy = samples.clone();
    let tee = tauri::async_runtime::spawn(async move {
        while let Some(chunk) = rx.recv().await {
            if let Ok(mut all) = copy.lock() {
                all.extend_from_slice(&chunk);
            }
            let _ = live_tx.send(chunk);
        }
    });

    let app = app.clone();
    let level_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mic = settings.mic.clone();
        let opened = tauri::async_runtime::spawn_blocking(move || {
            audio::start(mic, tx, move |rms| {
                let _ = level_app.emit("level", rms);
            })
        })
        .await;
        match opened {
            Ok(Ok(recorder)) => {
                let shared = app.state::<Shared>();
                let mut inner = shared.lock();
                if inner.generation == generation && inner.status.phase == "recording" {
                    inner.recorder = Some(recorder);
                } else {
                    // Stopped or cancelled while the microphone was still opening.
                    drop(inner);
                    drop(recorder);
                }
            }
            Ok(Err(e)) => return fail(&app, generation, e),
            Err(e) => return fail(&app, generation, e.to_string()),
        }
        if app.state::<Shared>().lock().generation != generation {
            return; // cancelled while the microphone was opening
        }
        if settings.auto_insert {
            tauri::async_runtime::spawn_blocking(inject::prepare);
        }

        let progress = app.clone();
        let live = gemini::live(&settings, live_rx, move |committed, interim| {
            let shared = progress.state::<Shared>();
            if shared.lock().generation != generation {
                return;
            }
            update(&progress, |s| {
                s.committed = committed.to_string();
                s.interim = interim.to_string();
            });
        })
        .await;

        let shared = app.state::<Shared>();
        if shared.lock().generation != generation {
            return;
        }
        // If the live session failed mid-way, keep recording until the user stops.
        if live.is_err() && shared.lock().status.phase == "recording" {
            update(&app, |s| s.message = "اتصال زنده برقرار نشد؛ ضبط ادامه دارد و پس از توقف تبدیل می‌شود.".into());
            while shared.lock().generation == generation && shared.lock().status.phase == "recording" {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        let _ = tee.await;
        if shared.lock().generation != generation {
            return;
        }
        let recorded = samples.lock().map(|s| s.clone()).unwrap_or_default();
        let audible = recorded.iter().any(|s| s.unsigned_abs() > 500);
        let raw = match live {
            Ok(text) if !text.trim().is_empty() => Ok(text),
            other if audible => {
                update(&app, |s| {
                    s.phase = "processing".into();
                    s.message = "تبدیل فایل ضبط‌شده…".into();
                });
                gemini::transcribe_file(&settings, audio::wav(&recorded), "audio/wav")
                    .await
                    .map_err(|e| match other {
                        Err(live_error) => live_error,
                        Ok(_) => e,
                    })
            }
            Ok(_) => Ok(String::new()),
            Err(e) => Err(e),
        };
        match raw {
            Ok(raw) if raw.trim().is_empty() => fail(&app, generation, "صدایی تشخیص داده نشد.".into()),
            Ok(raw) => finish(&app, generation, raw, "mic", true).await,
            Err(e) => fail(&app, generation, e),
        }
    });
}

/// Cleanup, history and (optionally) insertion of a finished transcript.
async fn finish(app: &AppHandle, generation: u64, raw: String, source: &str, may_insert: bool) {
    let shared = app.state::<Shared>();
    let settings = shared.lock().settings.clone();
    let raw = raw.trim().to_string();
    let mut text = raw.clone();
    let mut note = String::new();
    if settings.fix_terms || settings.tidy {
        update(app, |s| {
            s.phase = "processing".into();
            s.message = "در حال تمیزکاری متن…".into();
            s.raw = raw.clone();
        });
        match cleanup::run(&settings, &raw, settings.fix_terms, settings.tidy).await {
            Ok(cleaned) => text = cleaned,
            Err(e) => note = format!("تمیزکاری انجام نشد و متن خام استفاده شد: {e}"),
        }
    }
    if shared.lock().generation != generation {
        return;
    }
    {
        let mut inner = shared.lock();
        let id = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        inner.history.insert(0, HistoryItem { id, raw: raw.clone(), text: text.clone(), source: source.into() });
        inner.history.truncate(100);
        let _ = settings::save(&shared.history_path, &inner.history);
    }
    let _ = app.emit("history", ());

    let main_focused = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    let mut message = "آماده شد".to_string();
    // Set when the text could not be inserted and the user has to paste it.
    let mut not_inserted = false;
    if may_insert && settings.auto_insert {
        let (t, mode) = (text.clone(), settings.insert_mode.clone());
        let inserted = tauri::async_runtime::spawn_blocking(move || {
            if main_focused {
                // Nothing to type into: our own window is in front.
                inject::copy(&t)?;
                return Err("پنجره‌ی واگو فعال بود. متن در کلیپ‌بورد است؛ خودتان بچسبانید.".to_string());
            }
            let method = if mode == "type" { inject::Method::Type } else { inject::Method::Paste };
            inject::insert(&t, method)
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        match inserted {
            Ok(()) => message = "درج شد".into(),
            Err(e) => {
                message = e;
                not_inserted = true;
            }
        }
    }
    let has_note = !note.is_empty();
    // A failed insertion is the more important thing to tell.
    if has_note && !not_inserted {
        message = note;
    }
    let changed = raw != text;
    update(app, |s| {
        s.phase = "done".into();
        s.message = message;
        s.committed.clear();
        s.interim.clear();
        s.raw = raw;
        s.text = text;
    });
    if not_inserted {
        show_pill(app);
    }
    let seconds = if not_inserted { 12 } else if has_note || changed { 7 } else { 3 };
    hide_later(app, generation, Duration::from_secs(seconds));
}

/// Transcribes an audio file chosen by the user (never auto-inserted).
pub async fn transcribe_path(app: AppHandle, path: PathBuf) {
    let shared = app.state::<Shared>();
    let (settings, generation) = {
        let mut inner = shared.lock();
        if inner.status.phase == "recording" || inner.status.phase == "processing" {
            return;
        }
        inner.generation += 1;
        (inner.settings.clone(), inner.generation)
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    update(&app, |s| {
        *s = Status { phase: "processing".into(), message: format!("در حال تبدیل «{name}»…"), pinned: s.pinned, ..Default::default() };
    });
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mime = match ext.as_str() {
        "wav" => "audio/wav",
        "mp3" => "audio/mp3",
        "m4a" => "audio/m4a",
        "mp4" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "flac" => "audio/flac",
        "webm" => "audio/webm",
        "aif" | "aiff" => "audio/aiff",
        "mpeg" | "mpga" => "audio/mpeg",
        _ => return fail(&app, generation, "این قالب فایل صوتی پشتیبانی نمی‌شود.".into()),
    };
    let data = match std::fs::read(&path) {
        Ok(d) => d,
        Err(e) => return fail(&app, generation, format!("خواندن فایل ناموفق بود: {e}")),
    };
    match gemini::transcribe_file(&settings, data, mime).await {
        Ok(raw) if raw.trim().is_empty() => fail(&app, generation, "در این فایل گفتاری پیدا نشد.".into()),
        Ok(raw) => finish(&app, generation, raw, &name, false).await,
        Err(e) => fail(&app, generation, e),
    }
}
