//! Speech-to-text: gemini-transcribe-1 (files) and gemini-transcribe-live-1 (streaming).
use crate::settings::Settings;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use futures_util::{SinkExt, StreamExt};
use reqwest_websocket::{Message, RequestBuilderExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{timeout, Instant};

const HOST: &str = "https://generativelanguage.googleapis.com";
pub const FILE_MODEL: &str = "gemini-transcribe-1";
pub const LIVE_MODEL: &str = "gemini-transcribe-live-1";
const INLINE_LIMIT: usize = 14 * 1024 * 1024;

/// Terms that bias recognition towards Latin spelling inside Persian speech.
const BASE_VOCAB: &[&str] = &[
    "API", "API Key", "Python", "JavaScript", "TypeScript", "React", "GitHub", "Git", "Linux", "Ubuntu",
    "Windows", "Docker", "Gemini", "OpenAI", "ChatGPT", "email", "server", "database", "frontend",
    "backend", "deploy", "commit", "pull request", "bug", "update", "file", "link", "meeting",
];

pub fn client(s: &Settings) -> Result<reqwest::Client, String> {
    let mut b = reqwest::Client::builder().connect_timeout(Duration::from_secs(20));
    let proxy = s.proxy.trim();
    if !proxy.is_empty() {
        let p = reqwest::Proxy::all(proxy)
            .map_err(|e| format!("نشانی پروکسی نامعتبر است: {e}"))?
            .no_proxy(reqwest::NoProxy::from_string("localhost,127.0.0.1,::1"));
        b = b.proxy(p);
    }
    b.build().map_err(|e| e.to_string())
}

pub fn net_error(e: impl std::fmt::Display) -> String {
    format!("ارتباط با سرور برقرار نشد. اینترنت یا پروکسی/VPN را بررسی کنید. ({e})")
}

pub fn http_error(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/0/error/message"))
                .and_then(|m| m.as_str().map(String::from))
        })
        .unwrap_or_else(|| body.chars().take(200).collect());
    let hint = match status {
        400 if detail.contains("API key") => "کلید API نامعتبر است.",
        400 if detail.contains("location") => "Gemini در موقعیت فعلی شما در دسترس نیست؛ VPN یا پروکسی لازم است.",
        401 | 403 => "دسترسی رد شد؛ کلید API را بررسی کنید.",
        404 => "مدل یا نشانی پیدا نشد.",
        429 => "سهمیه یا محدودیت درخواست تمام شده است؛ کمی بعد دوباره تلاش کنید.",
        500..=599 => "سرور موقتاً در دسترس نیست.",
        _ => "درخواست ناموفق بود.",
    };
    format!("{hint} (HTTP {status}: {detail})")
}

pub async fn read_json(r: Result<reqwest::Response, reqwest::Error>) -> Result<Value, String> {
    let r = r.map_err(net_error)?;
    let status = r.status();
    let body = r.text().await.map_err(net_error)?;
    if !status.is_success() {
        return Err(http_error(status.as_u16(), &body));
    }
    serde_json::from_str(&body).map_err(|_| "پاسخ سرور قابل خواندن نبود.".into())
}

fn vocabulary(s: &Settings) -> Vec<String> {
    s.vocabulary
        .split(['\n', ',', '،'])
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(String::from)
        .chain(BASE_VOCAB.iter().map(|w| w.to_string()))
        .take(1000)
        .collect()
}

fn transcription_config(s: &Settings) -> Value {
    // Both language hints: Persian speech with embedded English (code-switching).
    json!({ "languageCodes": ["fa-IR", "en-US"], "customVocabulary": vocabulary(s) })
}

fn require_key(s: &Settings) -> Result<&str, String> {
    let key = s.api_key.trim();
    if key.is_empty() {
        Err("ابتدا Gemini API Key را در تنظیمات وارد کنید.".into())
    } else {
        Ok(key)
    }
}

async fn upload(c: &reqwest::Client, key: &str, data: Vec<u8>, mime: &str) -> Result<(String, String), String> {
    let start = c
        .post(format!("{HOST}/upload/v1beta/files"))
        .header("x-goog-api-key", key)
        .header("X-Goog-Upload-Protocol", "resumable")
        .header("X-Goog-Upload-Command", "start")
        .header("X-Goog-Upload-Header-Content-Length", data.len().to_string())
        .header("X-Goog-Upload-Header-Content-Type", mime)
        .json(&json!({ "file": { "display_name": "vagoo-audio" } }))
        .send()
        .await
        .map_err(net_error)?;
    let status = start.status();
    let url = start
        .headers()
        .get("x-goog-upload-url")
        .and_then(|h| h.to_str().ok())
        .map(String::from);
    let Some(url) = url.filter(|_| status.is_success()) else {
        return Err(http_error(status.as_u16(), &start.text().await.unwrap_or_default()));
    };
    let mut file = read_json(
        c.post(url)
            .header("X-Goog-Upload-Offset", "0")
            .header("X-Goog-Upload-Command", "upload, finalize")
            .body(data)
            .send()
            .await,
    )
    .await?["file"]
        .take();
    let name = file["name"].as_str().unwrap_or_default().to_string();
    for _ in 0..120 {
        if file["state"].as_str() != Some("PROCESSING") {
            break;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
        file = read_json(c.get(format!("{HOST}/v1beta/{name}")).header("x-goog-api-key", key).send().await).await?;
    }
    let uri = file["uri"].as_str().ok_or("بارگذاری فایل ناموفق بود.")?.to_string();
    Ok((name, uri))
}

/// Transcribes a whole recording with gemini-transcribe-1.
pub async fn transcribe_file(s: &Settings, data: Vec<u8>, mime: &str) -> Result<String, String> {
    let key = require_key(s)?;
    let c = client(s)?;
    let mut uploaded = None;
    let part = if data.len() <= INLINE_LIMIT {
        json!({ "inlineData": { "mimeType": mime, "data": B64.encode(&data) } })
    } else {
        let (name, uri) = upload(&c, key, data, mime).await?;
        uploaded = Some(name);
        json!({ "fileData": { "mimeType": mime, "fileUri": uri } })
    };
    let body = json!({
        "contents": [{ "role": "user", "parts": [part] }],
        "generationConfig": { "audioTranscriptionConfig": transcription_config(s) }
    });
    let result = read_json(
        c.post(format!("{HOST}/v1beta/models/{FILE_MODEL}:generateContent"))
            .header("x-goog-api-key", key)
            .timeout(Duration::from_secs(900))
            .json(&body)
            .send()
            .await,
    )
    .await;
    if let Some(name) = uploaded {
        let _ = c.delete(format!("{HOST}/v1beta/{name}")).header("x-goog-api-key", key).send().await;
    }
    let v = result?;
    let text: Vec<&str> = v["candidates"][0]["content"]["parts"]
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter_map(|p| p["text"].as_str().or_else(|| p["audioTranscription"]["text"].as_str()))
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Ok(text.join(" "))
}

fn join(committed: &mut String, segment: &str) {
    let segment = segment.trim();
    if !segment.is_empty() {
        if !committed.is_empty() {
            committed.push(' ');
        }
        committed.push_str(segment);
    }
}

/// Streams microphone chunks until the channel closes, then collects the final transcript.
/// Reconnects transparently when the server ends the session (10 minute limit).
pub async fn live(
    s: &Settings,
    mut audio: UnboundedReceiver<Vec<i16>>,
    on_text: impl Fn(&str, &str),
) -> Result<String, String> {
    let key = require_key(s)?.to_string();
    let c = client(s)?;
    let url = format!(
        "wss://{}/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent",
        HOST.trim_start_matches("https://")
    );
    let setup = json!({ "setup": {
        "model": format!("models/{LIVE_MODEL}"),
        "generationConfig": { "responseModalities": ["TEXT"] },
        "inputAudioTranscription": transcription_config(s)
    }});
    let mut committed = String::new();
    let mut interim = String::new();
    let mut ended = false;
    let mut reconnects = 0;

    'session: loop {
        let connect = async {
            let r = c.get(&url).header("x-goog-api-key", &key).upgrade().send().await.map_err(net_error)?;
            let status = r.status();
            if status.as_u16() >= 400 {
                return Err(http_error(status.as_u16(), "live connection refused"));
            }
            r.into_websocket().await.map_err(net_error)
        };
        let mut ws = timeout(Duration::from_secs(20), connect).await.map_err(net_error)??;
        ws.send(Message::Text(setup.to_string())).await.map_err(net_error)?;

        let mut ready = false;
        let mut deadline: Option<Instant> = None; // set once the audio stream has ended
        let mut quiet = Instant::now() + Duration::from_secs(20);

        loop {
            tokio::select! {
                chunk = audio.recv(), if ready && !ended => {
                    let msg = match chunk {
                        Some(chunk) => {
                            let bytes: Vec<u8> = chunk.iter().flat_map(|x| x.to_le_bytes()).collect();
                            json!({ "realtimeInput": { "audio": { "data": B64.encode(bytes), "mimeType": "audio/pcm;rate=16000" } } })
                        }
                        None => {
                            ended = true;
                            deadline = Some(Instant::now() + Duration::from_secs(12));
                            quiet = Instant::now() + Duration::from_millis(3000);
                            json!({ "realtimeInput": { "audioStreamEnd": true } })
                        }
                    };
                    if ws.send(Message::Text(msg.to_string())).await.is_err() {
                        break;
                    }
                }
                incoming = ws.next() => {
                    let value: Value = match incoming {
                        Some(Ok(Message::Text(t))) => serde_json::from_str(&t).unwrap_or_default(),
                        Some(Ok(Message::Binary(b))) => serde_json::from_slice(&b).unwrap_or_default(),
                        Some(Ok(Message::Close { reason, .. })) => {
                            if !ready {
                                return Err(format!("اتصال زنده رد شد: {reason}"));
                            }
                            break;
                        }
                        Some(Ok(_)) => continue,
                        Some(Err(e)) => {
                            if !ready { return Err(net_error(e)); }
                            break;
                        }
                        None => {
                            if !ready { return Err("اتصال زنده پیش از آماده‌شدن بسته شد.".into()); }
                            break;
                        }
                    };
                    if value.get("setupComplete").is_some() {
                        ready = true;
                    }
                    if value.get("goAway").is_some() && !ended {
                        break;
                    }
                    let content = &value["serverContent"];
                    let mut changed = false;
                    if let Some(t) = content["interimInputTranscription"]["text"].as_str() {
                        interim = t.to_string();
                        changed = true;
                    }
                    if content.get("inputTranscription").is_some() {
                        join(&mut committed, content["inputTranscription"]["text"].as_str().unwrap_or_default());
                        interim.clear();
                        changed = true;
                    }
                    if changed {
                        on_text(&committed, &interim);
                    }
                    if ended {
                        if changed {
                            let wait = if interim.is_empty() { 1200 } else { 3500 };
                            quiet = Instant::now() + Duration::from_millis(wait);
                        }
                        if content["turnComplete"].as_bool() == Some(true) && interim.is_empty() {
                            break 'session;
                        }
                    }
                }
                _ = tokio::time::sleep_until(deadline.map_or(quiet, |d| d.min(quiet))), if ended || !ready => {
                    if !ready {
                        return Err("سرور Gemini پاسخی نداد.".into());
                    }
                    break 'session;
                }
            }
        }
        // The socket ended.
        join(&mut committed, &interim);
        interim.clear();
        if ended {
            break;
        }
        reconnects += 1;
        if reconnects > 6 {
            return Err("اتصال زنده مرتباً قطع می‌شود.".into());
        }
    }
    join(&mut committed, &interim);
    Ok(committed)
}
