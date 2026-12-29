//! Native microphone capture (WASAPI / ALSA→PipeWire), converted to 16 kHz mono PCM16.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

pub const RATE: u32 = 16_000;
/// 100 ms at 16 kHz
const CHUNK: usize = 1_600;

/// Dropping the recorder stops the stream and flushes the last chunk.
pub struct Recorder {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub fn input_devices() -> Vec<String> {
    cpal::default_host()
        .input_devices()
        .map(|list| list.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

struct Resampler {
    step: f64,
    pos: f64,
    sum: f32,
    count: u32,
    last: f32,
    out: Vec<i16>,
}

impl Resampler {
    /// Averaging decimator (acts as a cheap low-pass); repeats samples when upsampling.
    fn push(&mut self, sample: f32) {
        self.sum += sample;
        self.count += 1;
        self.pos += 1.0;
        while self.pos >= self.step {
            if self.count > 0 {
                self.last = self.sum / self.count as f32;
                self.sum = 0.0;
                self.count = 0;
            }
            self.out.push((self.last.clamp(-1.0, 1.0) * 32767.0) as i16);
            self.pos -= self.step;
        }
    }
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    state: Arc<Mutex<Resampler>>,
    tx: UnboundedSender<Vec<i16>>,
    level: impl Fn(f32) + Send + 'static,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            let Ok(mut r) = state.lock() else { return };
            for frame in data.chunks(channels) {
                let mono = frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32;
                r.push(mono);
            }
            while r.out.len() >= CHUNK {
                let chunk: Vec<i16> = r.out.drain(..CHUNK).collect();
                let rms = (chunk.iter().map(|&s| (s as f32 / 32768.0).powi(2)).sum::<f32>() / CHUNK as f32).sqrt();
                level(rms);
                let _ = tx.send(chunk);
            }
        },
        |e| eprintln!("audio stream error: {e}"),
        None,
    )
}

pub fn start(
    mic: String,
    tx: UnboundedSender<Vec<i16>>,
    level: impl Fn(f32) + Send + 'static,
) -> Result<Recorder, String> {
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    // cpal streams are not Send, so the stream lives on its own thread.
    let thread = std::thread::spawn(move || {
        let open = || -> Result<(cpal::Stream, Arc<Mutex<Resampler>>), String> {
            let host = cpal::default_host();
            let device = (!mic.is_empty())
                .then(|| host.input_devices().ok()?.find(|d| d.name().ok().as_deref() == Some(&mic)))
                .flatten()
                .or_else(|| host.default_input_device())
                .ok_or("میکروفونی پیدا نشد.")?;
            let supported = device
                .default_input_config()
                .map_err(|e| format!("دسترسی به میکروفون ممکن نیست: {e}"))?;
            let config: cpal::StreamConfig = supported.config();
            let state = Arc::new(Mutex::new(Resampler {
                step: config.sample_rate.0 as f64 / RATE as f64,
                pos: 0.0,
                sum: 0.0,
                count: 0,
                last: 0.0,
                out: Vec::new(),
            }));
            let s = state.clone();
            let t = tx.clone();
            let stream = match supported.sample_format() {
                SampleFormat::F32 => build::<f32>(&device, &config, s, t, level),
                SampleFormat::I16 => build::<i16>(&device, &config, s, t, level),
                SampleFormat::U16 => build::<u16>(&device, &config, s, t, level),
                SampleFormat::I32 => build::<i32>(&device, &config, s, t, level),
                SampleFormat::U8 => build::<u8>(&device, &config, s, t, level),
                other => return Err(format!("قالب صدای میکروفون پشتیبانی نمی‌شود: {other:?}")),
            }
            .map_err(|e| format!("باز کردن میکروفون ناموفق بود: {e}"))?;
            stream.play().map_err(|e| format!("شروع ضبط ناموفق بود: {e}"))?;
            Ok((stream, state))
        };
        match open() {
            Ok((stream, state)) => {
                let _ = ready_tx.send(Ok(()));
                let _ = stop_rx.recv(); // returns when the Recorder is dropped
                drop(stream);
                if let Ok(mut r) = state.lock() {
                    let rest = std::mem::take(&mut r.out);
                    if !rest.is_empty() {
                        let _ = tx.send(rest);
                    }
                }
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        }
    });
    match ready_rx.recv_timeout(Duration::from_secs(8)) {
        Ok(Ok(())) => Ok(Recorder { stop: Some(stop_tx), thread: Some(thread) }),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("میکروفون پاسخ نمی‌دهد.".into()),
    }
}

pub fn wav(samples: &[i16]) -> Vec<u8> {
    let len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&len.to_le_bytes());
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}
