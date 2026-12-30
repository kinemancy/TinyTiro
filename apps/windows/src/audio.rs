//! WASAPI shared-mode default-input capture via `cpal`.
//! Buffers raw audio in memory only and converts to 16 kHz mono float32 on stop.

#![cfg(windows)]

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use std::sync::{Arc, Mutex};
use tinytiro_desktop::audio::{downmix_i16_to_mono_f32, resample_mono_linear, to_16k_mono_f32, TARGET_SAMPLE_RATE};

pub struct WinAudioCapture {
    stream: Option<Stream>,
    samples_f32: Arc<Mutex<Vec<f32>>>,
    samples_i16: Arc<Mutex<Vec<i16>>>,
    channels: usize,
    sample_rate: u32,
    is_i16: bool,
}

impl WinAudioCapture {
    pub fn start_default() -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "No default microphone found. Check Windows Sound settings.".to_string())?;
        let supported = device
            .default_input_config()
            .map_err(|e| format!("Could not read default mic format: {e}"))?;
        let sample_rate = supported.sample_rate().0;
        let channels = supported.channels() as usize;
        let config: StreamConfig = supported.clone().into();
        let samples_f32 = Arc::new(Mutex::new(Vec::<f32>::new()));
        let samples_i16 = Arc::new(Mutex::new(Vec::<i16>::new()));
        let err_fn = |err| eprintln!("[TinyTiro] audio input error: {err}");

        let (stream, is_i16) = match supported.sample_format() {
            SampleFormat::F32 => {
                let buf = Arc::clone(&samples_f32);
                let s = device
                    .build_input_stream(
                        &config,
                        move |data: &[f32], _| {
                            if let Ok(mut g) = buf.lock() {
                                g.extend_from_slice(data);
                            }
                        },
                        err_fn,
                        None,
                    )
                    .map_err(|e| format!("build_input_stream (f32): {e}"))?;
                (s, false)
            }
            SampleFormat::I16 => {
                let buf = Arc::clone(&samples_i16);
                let s = device
                    .build_input_stream(
                        &config,
                        move |data: &[i16], _| {
                            if let Ok(mut g) = buf.lock() {
                                g.extend_from_slice(data);
                            }
                        },
                        err_fn,
                        None,
                    )
                    .map_err(|e| format!("build_input_stream (i16): {e}"))?;
                (s, true)
            }
            SampleFormat::U16 => {
                let buf = Arc::clone(&samples_i16);
                let s = device
                    .build_input_stream(
                        &config,
                        move |data: &[u16], _| {
                            if let Ok(mut g) = buf.lock() {
                                g.extend(data.iter().map(|&v| v as i32 - 32768).map(|v| v as i16));
                            }
                        },
                        err_fn,
                        None,
                    )
                    .map_err(|e| format!("build_input_stream (u16): {e}"))?;
                (s, true)
            }
            other => {
                return Err(format!("Unsupported microphone sample format: {other:?}"));
            }
        };

        stream.play().map_err(|e| format!("audio play failed: {e}"))?;
        Ok(Self {
            stream: Some(stream),
            samples_f32,
            samples_i16,
            channels,
            sample_rate,
            is_i16,
        })
    }

    /// Stops capture and returns 16 kHz mono float32 samples (clearing internal buffers).
    pub fn stop(mut self) -> Vec<f32> {
        drop(self.stream.take());
        if self.is_i16 {
            let raw = std::mem::take(&mut *self.samples_i16.lock().unwrap());
            let mono = downmix_i16_to_mono_f32(&raw, self.channels);
            resample_mono_linear(&mono, self.sample_rate, TARGET_SAMPLE_RATE)
        } else {
            let raw = std::mem::take(&mut *self.samples_f32.lock().unwrap());
            to_16k_mono_f32(&raw, self.channels, self.sample_rate)
        }
    }
}
