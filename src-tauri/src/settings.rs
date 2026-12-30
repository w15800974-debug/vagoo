use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub api_key: String,
    pub proxy: String,
    pub hotkey: String,
    /// "paste" (clipboard, default) or "type" (Unicode keystrokes, Windows only)
    pub insert_mode: String,
    pub auto_insert: bool,
    pub fix_terms: bool,
    pub tidy: bool,
    pub vocabulary: String,
    pub mic: String,
    pub theme: String,
    /// "gemini" or "openai"
    pub provider: String,
    pub gemini_model: String,
    pub openai_base_url: String,
    pub openai_key: String,
    pub openai_model: String,
    pub thinking: String,
    pub autostart: bool,
    pub onboarded: bool,
    /// Format of the saved file; 0 = written by 1.0.x.
    #[serde(default)]
    pub version: u32,
}

const VERSION: u32 = 1;

impl Settings {
    /// 1.0.x saved "type" as the Windows default; typing was unreliable, so move to pasting once.
    pub fn migrate(&mut self) {
        if self.version < VERSION {
            self.insert_mode = "paste".into();
            self.version = VERSION;
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            proxy: String::new(),
            hotkey: "Ctrl+Alt+Space".into(),
            insert_mode: "paste".into(),
            auto_insert: true,
            fix_terms: true,
            tidy: false,
            vocabulary: String::new(),
            mic: String::new(),
            theme: "system".into(),
            provider: "gemini".into(),
            gemini_model: "gemini-3.5-flash-lite".into(),
            openai_base_url: "http://localhost:20128/v1".into(),
            openai_key: String::new(),
            openai_model: String::new(),
            thinking: "default".into(),
            autostart: false,
            onboarded: false,
            version: VERSION,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: u64,
    pub raw: String,
    pub text: String,
    pub source: String,
}

pub fn load<T: Default + for<'a> Deserialize<'a>>(path: &PathBuf) -> T {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Atomic write; the file is readable only by the owner (it may contain API keys).
pub fn save<T: Serialize>(path: &PathBuf, value: &T) -> Result<(), String> {
    let err = |e: std::io::Error| format!("ذخیره‌سازی ناموفق بود: {e}");
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(err)?;
    }
    let tmp = path.with_extension("tmp");
    let data = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    std::io::Write::write_all(&mut options.open(&tmp).map_err(err)?, &data).map_err(err)?;
    fs::rename(&tmp, path).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn old_files_move_to_paste_once_and_keep_later_choices() {
        let mut old: Settings = serde_json::from_str(r#"{"insertMode":"type","hotkey":"F9"}"#).unwrap();
        assert_eq!(old.version, 0);
        old.migrate();
        assert_eq!((old.insert_mode.as_str(), old.hotkey.as_str()), ("paste", "F9"));

        old.insert_mode = "type".into();
        let mut reloaded: Settings = serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
        reloaded.migrate();
        assert_eq!(reloaded.insert_mode, "type");
    }
}
