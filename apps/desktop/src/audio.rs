//! Shared audio conversion helpers: arbitrary interleaved PCM -> 16 kHz mono float32.
//!
//! Enforces TinyTiro's invariants:
//! - 16 kHz mono f32 in memory only (never written to disk)
//! - 0.3 s minimum utterance (`MIN_SAMPLES_16K = 4800`)

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
pub const MIN_UTTERANCE_SECONDS: f32 = 0.3;
pub const MIN_SAMPLES_16K: usize = 4_800; // 0.3 s * 16_000 Hz
pub const MAX_CALIBRATION_SECONDS: f32 = 10.0;
pub const MAX_CALIBRATION_SAMPLES_16K: usize = 160_000;

/// Downmix interleaved `f32` frames to mono.
pub fn downmix_to_mono_f32(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels == 0 || interleaved.is_empty() {
        return Vec::new();
    }
    if channels == 1 {
        return interleaved.to_vec();
    }
    let frames = interleaved.len() / channels;
    let inv = 1.0 / channels as f32;
    let mut out = Vec::with_capacity(frames);
    for frame in interleaved.chunks_exact(channels) {
        let sum: f32 = frame.iter().copied().sum();
        out.push(sum * inv);
    }
    out
}

/// Convert interleaved `i16` frames to mono `f32` in `[-1.0, 1.0]`.
pub fn downmix_i16_to_mono_f32(interleaved: &[i16], channels: usize) -> Vec<f32> {
    if channels == 0 || interleaved.is_empty() {
        return Vec::new();
    }
    let frames = interleaved.len() / channels;
    let scale = 1.0 / (32768.0 * channels as f32);
    let mut out = Vec::with_capacity(frames);
    for frame in interleaved.chunks_exact(channels) {
        let sum: f32 = frame.iter().map(|&s| s as f32).sum();
        out.push(sum * scale);
    }
    out
}

/// Linearly resample a mono `f32` signal from `src_rate` to `dst_rate`.
pub fn resample_mono_linear(mono: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if mono.is_empty() || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    if src_rate == dst_rate {
        return mono.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((mono.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as usize;
        if idx + 1 < mono.len() {
            let frac = (pos - idx as f64) as f32;
            out.push(mono[idx] * (1.0 - frac) + mono[idx + 1] * frac);
        } else {
            out.push(mono[mono.len() - 1]);
        }
    }
    out
}

/// Full pipeline for interleaved `f32` capture frames -> 16 kHz mono `f32`.
pub fn to_16k_mono_f32(interleaved: &[f32], channels: usize, src_rate: u32) -> Vec<f32> {
    let mono = downmix_to_mono_f32(interleaved, channels);
    resample_mono_linear(&mono, src_rate, TARGET_SAMPLE_RATE)
}

/// Duration in seconds at 16 kHz.
pub fn duration_seconds(samples_16k: &[f32]) -> f32 {
    samples_16k.len() as f32 / TARGET_SAMPLE_RATE as f32
}

/// Returns true if the utterance meets the 0.3 s minimum and contains non-zero signal.
pub fn meets_minimum_utterance(samples_16k: &[f32]) -> bool {
    if samples_16k.len() < MIN_SAMPLES_16K {
        return false;
    }
    samples_16k.iter().any(|&s| s.abs() > 1e-6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_and_resample_48k_stereo_to_16k_mono() {
        // 1 second of stereo 48 kHz constant signal (L=0.5, R=-0.5 -> mono 0.0; L=0.2, R=0.6 -> 0.4)
        let mut stereo = Vec::with_capacity(96_000);
        for _ in 0..48_000 {
            stereo.push(0.2);
            stereo.push(0.6);
        }
        let out = to_16k_mono_f32(&stereo, 2, 48_000);
        assert_eq!(out.len(), 16_000);
        assert!((out[0] - 0.4).abs() < 1e-5);
        assert!((duration_seconds(&out) - 1.0).abs() < 1e-4);
        assert!(meets_minimum_utterance(&out));
    }

    #[test]
    fn rejects_short_or_silent_utterances() {
        let too_short = vec![0.1f32; MIN_SAMPLES_16K - 1];
        assert!(!meets_minimum_utterance(&too_short));
        let silent = vec![0.0f32; TARGET_SAMPLE_RATE as usize];
        assert!(!meets_minimum_utterance(&silent));
    }

    #[test]
    fn converts_i16_stereo() {
        let frames = [16384i16, 16384i16, -16384i16, -16384i16];
        let mono = downmix_i16_to_mono_f32(&frames, 2);
        assert_eq!(mono.len(), 2);
        assert!((mono[0] - 0.5).abs() < 1e-4);
        assert!((mono[1] + 0.5).abs() < 1e-4);
    }
}
