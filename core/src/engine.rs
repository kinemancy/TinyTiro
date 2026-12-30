use crate::catalog::{Catalog, Pack};
use crate::ffi;
use std::ffi::CString;
use std::os::raw::c_void;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone)]
pub enum TranscribeOutcome {
    Success(String),
    NoSpeech,
    Failure(String),
}

pub struct Engine {
    models: *mut ffi::TinyAsrModels,
    loaded_pack: Option<String>,
    loaded_code: Option<String>,
    loaded_file: Option<String>,
    threads: u32,
    load_count: u32,
}

unsafe impl Send for Engine {}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Engine {
        Engine {
            models: std::ptr::null_mut(),
            loaded_pack: None,
            loaded_code: None,
            loaded_file: None,
            threads: detect_threads(),
            load_count: 0,
        }
    }

    pub fn threads(&self) -> u32 {
        self.threads
    }

    pub fn loaded_pack(&self) -> Option<&str> {
        self.loaded_pack.as_deref()
    }

    pub fn load_count(&self) -> u32 {
        self.load_count
    }

    pub fn debug_enabled() -> bool {
        let enabled = |k: &str| std::env::var(k).map(|v| v == "1").unwrap_or(false);
        enabled("TINYTIRO_DEBUG")
    }

    pub fn log(message: &str) {
        if Self::debug_enabled() {
            eprintln!("[TinyTiro] {message}");
        }
    }

    pub fn unload(&mut self) {
        if !self.models.is_null() {
            unsafe { ffi::tinyasr_free(self.models) };
            self.models = std::ptr::null_mut();
            if let Some(code) = self.loaded_code.take() {
                Self::log(&format!("unloaded model pack for '{code}'"));
            }
        }
        self.loaded_pack = None;
        self.loaded_code = None;
        self.loaded_file = None;
    }

    /// Loads a pack, freeing any previously warm pack first.
    pub fn load_pack(&mut self, pack: &Pack, models_dir: &Path, lang_code: &str) -> Result<(), String> {
        let model_path = models_dir.join(&pack.file);
        let vad_path = models_dir.join("silero_vad.onnx");
        let para_path = models_dir.join("tinypar.tpar");

        if !model_path.exists() {
            return Err(format!(
                "Language pack missing or corrupt — reinstall ({})",
                model_path.display()
            ));
        }
        if !vad_path.exists() {
            return Err(format!("VAD model missing ({}) — reinstall", vad_path.display()));
        }
        if !para_path.exists() {
            return Err(format!(
                "Paragraph model missing ({}) — reinstall",
                para_path.display()
            ));
        }

        // Free the old pack before loading the new one: one warm pack at a time.
        if !self.models.is_null() {
            self.unload();
        }

        let c_model = CString::new(model_path.to_string_lossy().as_bytes())
            .map_err(|_| "invalid model path".to_string())?;
        let c_vad = CString::new(vad_path.to_string_lossy().as_bytes())
            .map_err(|_| "invalid VAD path".to_string())?;
        let c_para = CString::new(para_path.to_string_lossy().as_bytes())
            .map_err(|_| "invalid paragraph path".to_string())?;

        let t0 = Instant::now();
        let mut err = [0 as std::os::raw::c_char; 512];
        let loaded = unsafe {
            ffi::tinyasr_load_file(c_model.as_ptr(), c_vad.as_ptr(), err.as_mut_ptr(), err.len())
        };
        if loaded.is_null() {
            let reason = unsafe { ffi::cstr_to_string(err.as_ptr()) };
            return Err(format!(
                "Language pack missing or corrupt — reinstall ({}): {}",
                pack.file,
                if reason.is_empty() { "unknown error" } else { &reason }
            ));
        }
        unsafe { ffi::tinyasr_set_threads(loaded, self.threads) };
        let mut para_err = [0 as std::os::raw::c_char; 512];
        let ok = unsafe {
            ffi::tinyasr_set_para_file(loaded, c_para.as_ptr(), para_err.as_mut_ptr(), para_err.len())
        };
        if ok != 1 {
            let reason = unsafe { ffi::cstr_to_string(para_err.as_ptr()) };
            unsafe { ffi::tinyasr_free(loaded) };
            return Err(format!(
                "Could not load tinypar paragraph model: {}",
                if reason.is_empty() { "unknown error" } else { &reason }
            ));
        }

        self.models = loaded;
        self.loaded_pack = Some(pack.id.clone());
        self.loaded_code = Some(lang_code.to_string());
        self.loaded_file = Some(pack.file.clone());
        self.load_count += 1;
        let elapsed = t0.elapsed().as_secs_f64() * 1000.0;
        Self::log(&format!(
            "loaded {} for '{}' in {:.0}ms (load #{}, threads={})",
            pack.file, lang_code, elapsed, self.load_count, self.threads
        ));
        Ok(())
    }

    fn ensure_pack(&mut self, pack: &Pack, models_dir: &Path, lang_code: &str) -> Result<(), String> {
        if !self.models.is_null() && self.loaded_pack.as_deref() == Some(pack.id.as_str()) {
            return Ok(());
        }
        self.load_pack(pack, models_dir, lang_code)
    }

    pub fn transcribe(
        &mut self,
        catalog: &Catalog,
        models_dir: &Path,
        samples: &[f32],
        lang_code: &str,
    ) -> TranscribeOutcome {
        let started = Instant::now();
        let canonical = match catalog.canonical_code(lang_code) {
            Some(c) => c,
            None => return TranscribeOutcome::Failure(format!("Unsupported language '{lang_code}'")),
        };
        let pack = match catalog.pack_for(&canonical) {
            Some(p) => p.clone(),
            None => {
                return TranscribeOutcome::Failure(format!(
                    "No language pack provides '{canonical}'"
                ))
            }
        };
        if let Err(e) = self.ensure_pack(&pack, models_dir, &canonical) {
            Self::log(&format!("utterance failed: {e}"));
            return TranscribeOutcome::Failure(e);
        }

        let result = self.run_file_locked(samples, &canonical);
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        let audio_seconds = samples.len() as f64 / 16_000.0;
        match &result {
            TranscribeOutcome::Success(text) => {
                let x = if elapsed_ms > 0.0 {
                    audio_seconds / (elapsed_ms / 1000.0)
                } else {
                    0.0
                };
                Self::log(&format!(
                    "utterance done: lang={} audio={:.2}s total={:.0}ms ({:.1}x realtime) chars={}",
                    canonical, audio_seconds, elapsed_ms, x, text.chars().count()
                ));
            }
            TranscribeOutcome::NoSpeech => {
                Self::log(&format!(
                    "utterance done: lang={} audio={:.2}s total={:.0}ms noSpeech",
                    canonical, audio_seconds, elapsed_ms
                ));
            }
            TranscribeOutcome::Failure(msg) => {
                Self::log(&format!("utterance failed: {msg}"));
            }
        }
        result
    }

    fn run_file_locked(&mut self, samples: &[f32], lang_code: &str) -> TranscribeOutcome {
        if self.models.is_null() {
            return TranscribeOutcome::Failure("Transcription failed: model not loaded".into());
        }
        let c_lang = match CString::new(lang_code) {
            Ok(c) => c,
            Err(_) => return TranscribeOutcome::Failure("Transcription failed: invalid language".into()),
        };
        let mut err = [0 as std::os::raw::c_char; 512];
        let file = unsafe {
            ffi::tinyasr_file_new(self.models, c_lang.as_ptr(), 0, err.as_mut_ptr(), err.len())
        };
        if file.is_null() {
            let reason = unsafe { ffi::cstr_to_string(err.as_ptr()) };
            return TranscribeOutcome::Failure(format!(
                "Transcription failed: {}",
                if reason.is_empty() { "unknown error" } else { &reason }
            ));
        }

        let mut pieces: Vec<String> = Vec::new();
        let drain = |file: *mut ffi::TinyAsrFile, pieces: &mut Vec<String>| {
            loop {
                let p = unsafe { ffi::tinyasr_file_next(file) };
                if p.is_null() {
                    break;
                }
                let s = unsafe { ffi::cstr_to_string(p) };
                pieces.push(s);
            }
        };

        if !samples.is_empty() {
            let chunk_size = 16_000usize;
            let mut offset = 0usize;
            while offset < samples.len() {
                let n = chunk_size.min(samples.len() - offset);
                unsafe { ffi::tinyasr_file_push(file, samples[offset..].as_ptr(), n) };
                offset += n;
                drain(file, &mut pieces);
            }
        }
        unsafe { ffi::tinyasr_file_finish(file) };
        drain(file, &mut pieces);
        unsafe { ffi::tinyasr_file_free(file) };

        let mut combined = String::from("[");
        let mut has_words = false;
        for piece in &pieces {
            let trimmed = piece.trim();
            if !(trimmed.starts_with('[') && trimmed.ends_with(']')) {
                return TranscribeOutcome::Failure(
                    "Could not build transcript text: malformed word JSON from tinyasr".into(),
                );
            }
            let inner = &trimmed[1..trimmed.len() - 1];
            if inner.is_empty() {
                continue;
            }
            if has_words {
                combined.push(',');
            }
            combined.push_str(inner);
            has_words = true;
        }
        combined.push(']');

        let mut out_len = 0usize;
        let mut join_err = [0 as std::os::raw::c_char; 512];
        let result_ptr = unsafe {
            ffi::tinytiro_join_words_json(
                combined.as_ptr() as *const std::os::raw::c_char,
                combined.len(),
                &mut out_len,
                join_err.as_mut_ptr(),
                join_err.len(),
            )
        };
        if result_ptr.is_null() {
            let reason = unsafe { ffi::cstr_to_string(join_err.as_ptr()) };
            return TranscribeOutcome::Failure(format!(
                "Could not build transcript text: {}",
                if reason.is_empty() { "unknown error" } else { &reason }
            ));
        }
        let bytes = unsafe { std::slice::from_raw_parts(result_ptr as *const u8, out_len) }.to_vec();
        unsafe { ffi::tinytiro_free(result_ptr as *mut c_void) };
        let text = match String::from_utf8(bytes) {
            Ok(t) => t,
            Err(_) => {
                return TranscribeOutcome::Failure(
                    "Could not build transcript text: transcript was not valid UTF-8".into(),
                )
            }
        };
        if text.trim().is_empty() {
            TranscribeOutcome::NoSpeech
        } else {
            TranscribeOutcome::Success(text)
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.unload();
    }
}

pub fn detect_threads() -> u32 {
    #[cfg(target_os = "macos")]
    {
        let name = match CString::new("hw.perflevel0.physicalcpu") {
            Ok(c) => c,
            Err(_) => return 4,
        };
        let mut value: i32 = 0;
        let mut size = std::mem::size_of::<i32>() as libc::size_t;
        let rc = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                &mut value as *mut i32 as *mut libc::c_void,
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc == 0 && value > 0 {
            return value as u32;
        }
        4
    }
    #[cfg(not(target_os = "macos"))]
    {
        std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(4)
    }
}

/// Join tinyasr word JSON via the shared C rule (same source compiled into CLI
/// and all shells).
pub fn join_words_json(json: &str) -> Result<String, String> {
    let mut out_len = 0usize;
    let mut err = [0 as std::os::raw::c_char; 512];
    let ptr = unsafe {
        ffi::tinytiro_join_words_json(
            json.as_ptr() as *const std::os::raw::c_char,
            json.len(),
            &mut out_len,
            err.as_mut_ptr(),
            err.len(),
        )
    };
    if ptr.is_null() {
        let reason = unsafe { ffi::cstr_to_string(err.as_ptr()) };
        return Err(if reason.is_empty() { "word join failed".into() } else { reason });
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, out_len) }.to_vec();
    unsafe { ffi::tinytiro_free(ptr as *mut c_void) };
    String::from_utf8(bytes).map_err(|_| "transcript was not valid UTF-8".to_string())
}
