mod audio;
mod cleanup;
mod gemini;
mod platform;
mod session;
mod settings;

use session::{Shared, Status};
use settings::{HistoryItem, Settings};
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_opener::OpenerExt as _;
use vagoo_inject as inject;

pub fn show_main(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = handle.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
    });
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    settings: Settings,
    status: Status,
    history: Vec<HistoryItem>,
    platform: &'static str,
    hotkey_error: String,
}

#[derive(Default)]
struct HotkeyError(Mutex<String>);

#[tauri::command]
fn snapshot(shared: State<Shared>, hotkey_error: State<HotkeyError>) -> Snapshot {
    let inner = shared.lock();
    Snapshot {
        settings: inner.settings.clone(),
        status: inner.status.clone(),
        history: inner.history.clone(),
        platform: if cfg!(windows) { "windows" } else { "linux" },
        hotkey_error: hotkey_error.0.lock().map(|e| e.clone()).unwrap_or_default(),
    }
}

fn apply_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let result = platform::register_hotkey(app, hotkey);
    if let Ok(mut e) = app.state::<HotkeyError>().0.lock() {
        *e = result.clone().err().unwrap_or_default();
    }
    result
}

/// Keeps native decorations (title bar, tray menu) in step with the chosen theme.
fn apply_theme(app: &AppHandle, theme: &str) {
    app.set_theme(match theme {
        "dark" => Some(tauri::Theme::Dark),
        "light" => Some(tauri::Theme::Light),
        _ => None,
    });
}

/// Saves settings; returns a warning when the shortcut or autostart could not be applied.
#[tauri::command]
fn save_settings(app: AppHandle, shared: State<Shared>, mut settings: Settings) -> Result<String, String> {
    let old = {
        let mut inner = shared.lock();
        std::mem::replace(&mut inner.settings, settings.clone())
    };
    let mut warning = String::new();
    if old.hotkey != settings.hotkey {
        if let Err(e) = apply_hotkey(&app, &settings.hotkey) {
            // Never leave the user without a shortcut: go back to the one that worked.
            warning = format!("{e} — میانبر قبلی ({}) حفظ شد.", old.hotkey);
            settings.hotkey = old.hotkey.clone();
            shared.lock().settings.hotkey = old.hotkey.clone();
            let _ = apply_hotkey(&app, &old.hotkey);
        }
    }
    settings::save(&shared.settings_path, &settings)?;
    if old.autostart != settings.autostart {
        let auto = app.autolaunch();
        let r = if settings.autostart { auto.enable() } else { auto.disable() };
        if let Err(e) = r {
            warning = format!("تنظیم اجرای خودکار ناموفق بود: {e}");
        }
    }
    if old.theme != settings.theme {
        apply_theme(&app, &settings.theme);
    }
    let _ = app.emit("settings", settings);
    Ok(warning)
}

#[tauri::command]
fn toggle_recording(app: AppHandle) {
    session::toggle(&app);
}

#[tauri::command]
fn cancel_recording(app: AppHandle) {
    session::cancel(&app);
}

#[tauri::command]
fn set_pinned(app: AppHandle, shared: State<Shared>, pinned: bool) {
    let status = {
        let mut inner = shared.lock();
        inner.status.pinned = pinned;
        inner.status.clone()
    };
    let _ = app.emit("status", status);
}

#[tauri::command]
fn close_pill(app: AppHandle, shared: State<Shared>) {
    let recording = shared.lock().status.phase == "recording";
    if recording {
        session::cancel(&app);
    } else {
        set_pinned(app.clone(), shared, false);
        session::hide_pill(&app);
    }
}

#[tauri::command]
fn show_window(app: AppHandle) {
    show_main(&app);
}

/// Manual dragging works with non-activatable windows and any display scaling.
#[tauri::command]
fn pill_drag(app: AppHandle, shared: State<Shared>, start: bool) {
    let Some(pill) = app.get_webview_window("pill") else { return };
    let Ok(cursor) = app.cursor_position() else { return };
    let mut inner = shared.lock();
    if start {
        if let Ok(pos) = pill.outer_position() {
            inner.drag = Some((cursor.x - pos.x as f64, cursor.y - pos.y as f64));
        }
    } else if let Some((dx, dy)) = inner.drag {
        let position = ((cursor.x - dx) as i32, (cursor.y - dy) as i32);
        inner.pill_position = Some(position);
        drop(inner);
        let _ = pill.set_position(tauri::PhysicalPosition::new(position.0, position.1));
    }
}

#[tauri::command]
async fn copy_text(text: String) -> Result<(), String> {
    inject::copy(&text)
}

#[tauri::command]
async fn pick_audio_file(app: AppHandle) {
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        dialog
            .file()
            .add_filter("Audio", &["wav", "mp3", "m4a", "mp4", "aac", "ogg", "oga", "opus", "flac", "webm", "aiff", "aif", "mpeg", "mpga"])
            .blocking_pick_file()
    })
    .await;
    if let Some(path) = picked.ok().flatten().and_then(|p| p.into_path().ok()) {
        session::transcribe_path(app, path).await;
    }
}

#[tauri::command]
async fn transcribe_path(app: AppHandle, path: String) {
    session::transcribe_path(app, path.into()).await;
}

#[tauri::command]
async fn reclean(shared: State<'_, Shared>, text: String, fix_terms: bool, tidy: bool) -> Result<String, String> {
    let settings = shared.lock().settings.clone();
    cleanup::run(&settings, &text, fix_terms, tidy).await
}

#[tauri::command]
async fn list_models(settings: Settings) -> Result<Vec<String>, String> {
    cleanup::list_models(&settings).await
}

#[tauri::command]
async fn list_mics() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(audio::input_devices).await.unwrap_or_default()
}

#[tauri::command]
async fn keyboard_ready() -> bool {
    tauri::async_runtime::spawn_blocking(inject::keyboard_ready).await.unwrap_or(false)
}

#[tauri::command]
fn clear_history(app: AppHandle, shared: State<Shared>) -> Result<(), String> {
    let mut inner = shared.lock();
    inner.history.clear();
    settings::save(&shared.history_path, &inner.history)?;
    let _ = app.emit("history", ());
    Ok(())
}

#[tauri::command]
fn open_link(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("invalid url".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let menu = Menu::with_items(
        app,
        &[
            &item("toggle", "شروع / توقف ضبط")?,
            &item("copy_raw", "کپی آخرین متن خام")?,
            &item("copy", "کپی آخرین متن نهایی")?,
            &PredefinedMenuItem::separator(app)?,
            &item("open", "باز کردن واگو")?,
            &item("quit", "خروج")?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id("vagoo")
        .menu(&menu)
        .tooltip("واگو — Vagoo")
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => session::toggle(app),
            "open" => show_main(app),
            "quit" => app.exit(0),
            id @ ("copy" | "copy_raw") => {
                let text = app.state::<Shared>().lock().history.first().map(|h| {
                    if id == "copy_raw" { h.raw.clone() } else { h.text.clone() }
                });
                if let Some(text) = text {
                    let _ = inject::copy(&text);
                }
            }
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    // Left click opens the window on Windows (Linux indicators only show the menu).
    #[cfg(windows)]
    {
        use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
        tray = tray.show_menu_on_left_click(false).on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    }
    tray.build(app)?;
    Ok(())
}

pub fn run() {
    #[cfg(target_os = "linux")]
    {
        // Under XWayland GNOME honours always-on-top, window positioning and no-focus hints.
        // (Not through GDK_BACKEND: browsers opened by us would inherit it.)
        if std::env::var_os("DISPLAY").is_some() {
            gtk::gdk::set_allowed_backends("x11");
        }
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if args.iter().any(|a| a == "--toggle") {
                session::toggle(app);
            } else {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::Builder::new().args(["--hidden"]).build())
        .manage(HotkeyError::default())
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            let settings_path = dir.join("settings.json");
            let history_path = dir.join("history.json");
            let mut loaded: Settings = settings::load(&settings_path);
            loaded.migrate();
            let history: Vec<HistoryItem> = settings::load(&history_path);
            let hotkey = loaded.hotkey.clone();
            apply_theme(app.handle(), &loaded.theme);
            let mut inner = session::Inner::default();
            inner.settings = loaded;
            inner.history = history;
            inner.status.phase = "idle".into();
            app.manage(Shared { inner: Mutex::new(inner), settings_path, history_path });

            if let Some(pill) = app.get_webview_window("pill") {
                platform::configure_pill(&pill);
                platform::place_pill(&pill);
            }
            if let Err(e) = build_tray(app) {
                eprintln!("tray unavailable: {e}");
            }
            let _ = apply_hotkey(app.handle(), &hotkey);

            let args: Vec<String> = std::env::args().collect();
            if args.iter().any(|a| a == "--toggle") {
                session::toggle(app.handle());
            } else if !args.iter().any(|a| a == "--hidden") {
                show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing a window only hides it; the app stays in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            save_settings,
            toggle_recording,
            cancel_recording,
            set_pinned,
            close_pill,
            show_window,
            pill_drag,
            copy_text,
            pick_audio_file,
            transcribe_path,
            reclean,
            list_models,
            list_mics,
            keyboard_ready,
            clear_history,
            open_link
        ])
        .run(tauri::generate_context!())
        .expect("error while running Vagoo");
}
