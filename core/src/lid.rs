use crate::catalog::Catalog;
use crate::ffi;
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::CString;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct CalibrationCandidate {
    pub code: String,
    pub name_en: String,
    pub native_name: String,
    pub group: String,
    pub pack: String,
    pub variant_label: Option<String>,
    pub p: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CalibrationResult {
    pub candidates: Vec<CalibrationCandidate>,
    pub sure: bool,
    pub speech_seconds: f32,
}

struct LidGuard(*mut ffi::TinylidModel);
impl Drop for LidGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { ffi::tinylid_free(self.0) };
        }
    }
}

pub const SURE_MIN_P: f32 = 0.45;
pub const SURE_MIN_GAP: f32 = 0.15;

fn normalize(s: &str) -> String {
    s.replace('_', "-").to_ascii_lowercase()
}

fn base_code(s: &str) -> String {
    normalize(s).split('-').next().unwrap_or("").to_string()
}

fn resolve_group(catalog: &Catalog, class_code: &str) -> Option<String> {
    if class_code.eq_ignore_ascii_case("other") || class_code.eq_ignore_ascii_case("nospeech") {
        return None;
    }
    if let Some(l) = catalog.language(class_code) {
        return Some(l.group.clone());
    }
    let norm = normalize(class_code);
    for l in &catalog.languages {
        if normalize(&l.code) == norm || normalize(&l.group) == norm {
            return Some(l.group.clone());
        }
    }
    let base = base_code(class_code);
    if base.is_empty() {
        return None;
    }
    // Direct code base match (e.g. tinylid "sr" -> sr, "no" -> group no).
    for l in &catalog.languages {
        if base_code(&l.code) == base {
            return Some(l.group.clone());
        }
    }
    // Group primary base match (e.g. "uz" -> group uz via uz-Latn, "ku" -> ku-Kurmanji).
    for l in &catalog.languages {
        if l.primary && base_code(&l.code) == base {
            return Some(l.group.clone());
        }
    }
    None
}

/// Aggregate per-class probabilities (indexed like tinylid_language) into
/// language groups. Pure logic, unit-tested with mocked vectors.
pub fn aggregate_group_probs(
    catalog: &Catalog,
    class_codes: &[String],
    probs: &[f32],
) -> Vec<(String, f32)> {
    let mut group_probs: HashMap<String, f32> = HashMap::new();
    for (i, class_code) in class_codes.iter().enumerate() {
        if let Some(group) = resolve_group(catalog, class_code) {
            if let Some(p) = probs.get(i) {
                *group_probs.entry(group).or_insert(0.0) += *p;
            }
        }
    }
    let total: f32 = group_probs.values().sum();
    if total > 0.0 {
        for v in group_probs.values_mut() {
            *v /= total;
        }
    }
    let mut ranked: Vec<(String, f32)> =
        group_probs.into_iter().filter(|(_, p)| *p > 0.0).collect();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    ranked
}

/// Setup-only spoken language calibration. Loads tinylid on demand, frees it
/// before returning, and never writes or logs the audio. Returns ranked
/// language groups (top 3) with probabilities and a confidence flag.
pub fn calibrate(
    catalog: &Catalog,
    models_dir: &Path,
    pcm: &[f32],
) -> Result<CalibrationResult, String> {
    let lid_path = models_dir.join("tinylid.bin");
    let vad_path = models_dir.join("silero_vad.onnx");
    if !lid_path.exists() {
        return Err("Calibration model missing (tinylid.bin) — install tinylid".into());
    }
    if !vad_path.exists() {
        return Err("VAD model missing (silero_vad.onnx) — install shared files".into());
    }
    let lid_bytes = std::fs::read(&lid_path).map_err(|e| format!("read tinylid.bin: {e}"))?;
    let vad_bytes = std::fs::read(&vad_path).map_err(|e| format!("read silero_vad.onnx: {e}"))?;
    if pcm.is_empty() {
        return Err("No speech detected".into());
    }
    let model = unsafe { ffi::tinylid_load(lid_bytes.as_ptr(), lid_bytes.len()) };
    if model.is_null() {
        return Err("Could not load tinylid model (corrupt tinylid.bin?)".into());
    }
    let guard = LidGuard(model);
    let model = guard.0;
    if unsafe { ffi::tinylid_set_vad(model, vad_bytes.as_ptr(), vad_bytes.len()) } != 0 {
        return Err("Could not load Silero VAD for calibration".into());
    }
    let threads = crate::engine::detect_threads();
    unsafe { ffi::tinylid_set_threads(model, threads) };

    let mut speech = vec![0f32; pcm.len()];
    let speech_n = unsafe {
        ffi::tinylid_speech(model, pcm.as_ptr(), pcm.len(), speech.as_mut_ptr())
    };
    if speech_n < 0 {
        return Err("tinylid_speech failed".into());
    }
    let speech_n = speech_n as usize;
    if speech_n == 0 {
        return Err("No speech detected".into());
    }
    let speech_seconds = speech_n as f32 / 16_000.0;
    let speech = &speech[..speech_n];

    let num = unsafe { ffi::tinylid_num_languages(model) } as usize;
    if num == 0 {
        return Err("tinylid model has no language classes".into());
    }
    let mut probs = vec![0f32; num];
    let rc = unsafe {
        ffi::tinylid_predict_parallel(
            model,
            speech.as_ptr(),
            speech.len(),
            16_000,
            1,
            probs.as_mut_ptr(),
        )
    };
    if rc != 0 {
        return Err("tinylid_predict failed".into());
    }

    // Restrict the full distribution to the curated catalogue codes, then
    // aggregate variant probabilities into language groups.
    let codes_csv = catalog
        .languages
        .iter()
        .map(|l| l.code.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let c_codes = CString::new(codes_csv).map_err(|_| "invalid catalogue codes".to_string())?;
    let mut restricted = vec![0f32; num];
    let rc = unsafe {
        ffi::tinylid_restrict(model, probs.as_ptr(), c_codes.as_ptr(), restricted.as_mut_ptr())
    };
    let effective = if rc == 0 { &restricted[..] } else { &probs[..] };

    let mut class_codes = Vec::with_capacity(num);
    for i in 0..num {
        let class_ptr = unsafe { ffi::tinylid_language(model, i as u32) };
        class_codes.push(unsafe { ffi::cstr_to_string(class_ptr) });
    }
    let ranked = aggregate_group_probs(catalog, &class_codes, effective);

    let mut candidates = Vec::new();
    for (group, p) in ranked.into_iter().take(3) {
        let Some(primary) = catalog.primary_for_group(&group) else { continue };
        let Some(pack) = catalog.pack_for(&primary.code) else { continue };
        candidates.push(CalibrationCandidate {
            code: primary.code.clone(),
            name_en: primary.name_en.clone(),
            native_name: primary.native_name.clone(),
            group: primary.group.clone(),
            pack: pack.id.clone(),
            variant_label: primary.variant_label.clone(),
            p,
        });
    }
    if candidates.is_empty() {
        return Err("No language candidates matched the catalogue".into());
    }
    let top = candidates[0].p;
    let second = candidates.get(1).map(|c| c.p).unwrap_or(0.0);
    let sure = top >= SURE_MIN_P && (top - second) >= SURE_MIN_GAP;
    Ok(CalibrationResult { candidates, sure, speech_seconds })
}

/// Raw `tinylid_detect` over all primary codes, used to cross-check the
/// group-aggregated ranking in tests. Returns (code, p) or 0 result as Err.
pub fn detect_cross_check(models_dir: &Path, pcm: &[f32]) -> Result<(String, f32), String> {
    let lid_path = models_dir.join("tinylid.bin");
    let vad_path = models_dir.join("silero_vad.onnx");
    let lid_bytes = std::fs::read(&lid_path).map_err(|e| format!("read tinylid.bin: {e}"))?;
    let vad_bytes = std::fs::read(&vad_path).map_err(|e| format!("read silero_vad.onnx: {e}"))?;
    let model = unsafe { ffi::tinylid_load(lid_bytes.as_ptr(), lid_bytes.len()) };
    if model.is_null() {
        return Err("tinylid_load failed".into());
    }
    let _guard = LidGuard(model);
    if unsafe { ffi::tinylid_set_vad(model, vad_bytes.as_ptr(), vad_bytes.len()) } != 0 {
        return Err("tinylid_set_vad failed".into());
    }
    let catalog = Catalog::embedded()?;
    let candidates = catalog
        .languages
        .iter()
        .filter(|l| l.primary)
        .map(|l| l.code.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let c_candidates = CString::new(candidates).map_err(|_| "bad candidates".to_string())?;
    let mut out = [0 as std::os::raw::c_char; 64];
    let mut p = 0f32;
    let rc = unsafe {
        ffi::tinylid_detect(
            model,
            pcm.as_ptr(),
            pcm.len(),
            c_candidates.as_ptr(),
            out.as_mut_ptr(),
            out.len(),
            &mut p,
        )
    };
    if rc != 1 {
        return Err(format!("tinylid_detect returned {rc}"));
    }
    let code = unsafe { cstr_from_buf(&out) };
    Ok((code, p))
}

unsafe fn cstr_from_buf(buf: &[std::os::raw::c_char]) -> String {
    let p = buf.as_ptr();
    ffi::cstr_to_string(p)
}
