use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tempfile::TempDir;
use tinytiro_core::catalog::{Catalog, Manifest};
use tinytiro_core::config::Config;
use tinytiro_core::engine::{join_words_json, TranscribeOutcome};
use tinytiro_core::lid::{aggregate_group_probs, detect_cross_check};
use tinytiro_core::Core;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn gunzip_file(src: &Path, dst: &Path) {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let f = std::fs::File::open(src).unwrap_or_else(|e| panic!("open {}: {e}", src.display()));
    let mut dec = GzDecoder::new(f);
    let mut out = Vec::new();
    dec.read_to_end(&mut out).unwrap();
    std::fs::write(dst, out).unwrap();
}

fn read_wav_f32(path: &Path) -> Vec<f32> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert!(&bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE", "not a RIFF/WAVE file");
    let mut pos = 12usize;
    let mut format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits = 0u16;
    let mut data: Option<&[u8]> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body_start = pos + 8;
        let body_end = (body_start + size).min(bytes.len());
        let body = &bytes[body_start..body_end];
        match id {
            b"fmt " => {
                format = u16::from_le_bytes(body[0..2].try_into().unwrap());
                channels = u16::from_le_bytes(body[2..4].try_into().unwrap());
                sample_rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
                bits = u16::from_le_bytes(body[14..16].try_into().unwrap());
            }
            b"data" => {
                data = Some(body);
                break;
            }
            _ => {}
        }
        pos = body_start + size + (size % 2);
    }
    assert_eq!(channels, 1, "test clips must be mono");
    assert_eq!(sample_rate, 16_000, "test clips must be 16 kHz");
    let data = data.expect("WAV has no data chunk");
    if format == 1 && bits == 16 {
        data.chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect()
    } else if format == 3 && bits == 32 {
        data.chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect()
    } else {
        panic!("unsupported WAV format {format} / {bits} bits");
    }
}

fn clip(name: &str) -> Vec<f32> {
    read_wav_f32(&root().join("tests/clips").join(format!("{name}.wav")))
}

fn model_available(name: &str) -> bool {
    root().join("tinyasr/models").join(name).exists()
}

#[test]
fn manifest_and_catalogue_validate() {
    let catalog = Catalog::embedded().expect("embedded catalogue");
    catalog.validate().expect("catalogue validation");
    assert_eq!(catalog.manifest.schema, 1);
    assert_eq!(catalog.manifest.tinyasr.c_api, 10);
    assert_eq!(
        catalog.manifest.tinyasr.commit,
        "c2e03f26442ab2e4b9e14c3919a85eede2f86d84"
    );
    assert_eq!(catalog.manifest.packs.len(), 38);
    assert_eq!(catalog.manifest.shared.len(), 3);
    assert_eq!(catalog.languages.len(), 94);
    let shared_ids: Vec<&str> = catalog.manifest.shared.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(shared_ids, vec!["silero-vad", "tinypar", "tinylid"]);
    assert!(catalog.manifest.shared.iter().all(|s| s.archive_sha256.len() == 64));
    assert!(catalog.manifest.packs.iter().all(|p| p.archive_sha256.len() == 64));

    // Pack resolution: canonical pack, including codes that appear in several packs.
    assert_eq!(catalog.pack_for("en").unwrap().id, "en-ru-uk");
    assert_eq!(catalog.pack_for("tr").unwrap().id, "tr-az");
    assert_eq!(catalog.pack_for("fr").unwrap().id, "fr-de");
    assert_eq!(catalog.pack_for("de").unwrap().id, "fr-de");
    assert_eq!(catalog.pack_for("az").unwrap().id, "tr-az");
    assert_eq!(catalog.pack_for("bn").unwrap().id, "bn");
    assert_eq!(catalog.pack_for("fa").unwrap().id, "fa");
    assert_eq!(catalog.pack_for("zh-Hant").unwrap().id, "zh");
    assert_eq!(catalog.pack_for("sr_latn").unwrap().id, "bg-sr-hr-bs-sl-mk");
    assert_eq!(catalog.pack_for("no-Nynorsk").unwrap().id, "nl-sv-no-da-is-af");
    assert_eq!(catalog.pack_for("uz-Cyrl").unwrap().id, "uz");

    // Variant grouping: one primary per group, variants resolve to the same pack.
    let zh = catalog.group_codes("zh");
    assert_eq!(zh.len(), 2);
    assert!(zh[0].primary && zh[0].code == "zh-Hans");
    let no = catalog.group_codes("no");
    assert_eq!(no.iter().map(|l| l.code.as_str()).collect::<Vec<_>>(), vec!["no-Bokmål", "no-Nynorsk"]);
    assert!(catalog.language("no-Bokmål").unwrap().native_name.contains("bokmål"));
    assert_eq!(catalog.language("tr").unwrap().native_name, "Türkçe");
    assert_eq!(catalog.language("fr").unwrap().native_name, "Français");
    assert_eq!(catalog.language("ar-EG").unwrap().group, "ar");
    assert_eq!(catalog.language("hy").unwrap().native_name, "Հայերեն");
}

#[test]
fn config_roundtrip_and_variable_n_cycle() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let models = dir.path().join("models");
    let mut core = Core::open_with_options(data.clone(), models.clone(), None, false).unwrap();
    assert!(data.join("config.json").exists());
    let cfg = Config::load(&data.join("config.json")).unwrap();
    assert_eq!(cfg.schema, 1);
    assert_eq!(cfg.active, vec!["en"]);
    assert_eq!(cfg.current, "en");
    assert_eq!(cfg.schema, 1);
    if cfg!(target_os = "macos") {
        assert_eq!(cfg.hotkey_toggle, "Option+Space");
        assert_eq!(cfg.hotkey_next, "Option+Shift+Space");
    } else {
        assert_eq!(cfg.hotkey_toggle, "Ctrl+Alt+Space");
        assert_eq!(cfg.hotkey_next, "Ctrl+Alt+Shift+Space");
    }
    assert!(cfg.sounds);
    assert!(!cfg.launch_at_login);

    // N = 2
    core.set_active(&["en".into(), "fr".into()]).unwrap();
    core.set_current("en").unwrap();
    assert_eq!(core.cycle_next().unwrap(), "fr");
    assert_eq!(core.cycle_next().unwrap(), "en");

    // N = 1 is a no-op
    core.set_active(&["fr".into()]).unwrap();
    assert_eq!(core.config.current, "fr");
    assert_eq!(core.cycle_next().unwrap(), "fr");

    // N = 4
    core.set_active(&["en".into(), "tr".into(), "fr".into(), "de".into()]).unwrap();
    core.set_current("en").unwrap();
    assert_eq!(core.cycle_next().unwrap(), "tr");
    assert_eq!(core.cycle_next().unwrap(), "fr");
    assert_eq!(core.cycle_next().unwrap(), "de");
    assert_eq!(core.cycle_next().unwrap(), "en");

    // Validation and partial updates
    assert!(core.set_active(&["zz".into()]).is_err());
    assert!(core.set_active(&[]).is_err());
    assert!(core.set_current("da").is_err());
    core.update_config(&json!({"sounds": false, "hotkey_toggle": "Option+Space", "launch_at_login": false}))
        .unwrap();
    assert!(!core.config.sounds);

    // Persistence across reopen
    drop(core);
    let cfg2 = Config::load(&data.join("config.json")).unwrap();
    assert_eq!(cfg2.active, vec!["en", "tr", "fr", "de"]);
    assert_eq!(cfg2.current, "en");
    assert!(!cfg2.sounds);
    let core2 = Core::open_with_options(data, models, None, false).unwrap();
    assert_eq!(core2.config.active, vec!["en", "tr", "fr", "de"]);

    // Standalone Config roundtrip with custom hotkeys
    let custom_path = dir.path().join("custom/config.json");
    let mut custom = Config::default_v1();
    custom.hotkey_toggle = "Ctrl+Alt+F9".into();
    custom.hotkey_next = "Ctrl+Alt+Shift+F9".into();
    custom.sounds = false;
    custom.launch_at_login = true;
    custom.save(&custom_path).unwrap();
    let loaded = Config::load(&custom_path).unwrap();
    assert_eq!(loaded, custom);
}

#[test]
fn pack_sharing_removal_and_corrupt_detection() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let models = dir.path().join("models");
    std::fs::create_dir_all(&models).unwrap();
    // Stage minimal files: shared files present, pack files deliberately corrupt.
    std::fs::write(models.join("silero_vad.onnx"), b"dummy").unwrap();
    std::fs::write(models.join("tinypar.tpar"), b"dummy").unwrap();
    std::fs::write(models.join("en-ru-uk.tzf"), b"not a valid model").unwrap();
    std::fs::write(models.join("fr-de.tzf"), b"not a valid model").unwrap();

    let mut core = Core::open_with_options(data, models.clone(), None, false).unwrap();
    assert_eq!(core.pack_status(core.catalog.manifest.pack("fr-de").unwrap()), "installed");
    core.set_active(&["en".into(), "fr".into()]).unwrap();

    // Removing a pack that is still active is rejected.
    let err = core.remove_pack("fr-de").unwrap_err();
    assert!(err.contains("still used by active"), "unexpected: {err}");
    assert!(models.join("fr-de.tzf").exists());

    // Remove after deactivating: also frees sibling de.
    core.set_active(&["en".into()]).unwrap();
    assert!(core.remove_pack("fr-de").unwrap());
    assert!(!models.join("fr-de.tzf").exists());
    assert_eq!(core.pack_status(core.catalog.manifest.pack("fr-de").unwrap()), "missing");

    // Corrupt pack: dictation reports missing/corrupt — reinstall and status becomes corrupted.
    let samples = clip("en-typical");
    match core.transcribe(&samples, "en") {
        TranscribeOutcome::Failure(msg) => {
            assert!(msg.contains("missing or corrupt"), "message: {msg}");
            assert!(msg.contains("reinstall"), "message: {msg}");
        }
        other => panic!("expected corrupt pack failure, got {other:?}"),
    }
    assert_eq!(core.pack_status(core.catalog.manifest.pack("en-ru-uk").unwrap()), "corrupted");

    // Unsupported language fails clearly.
    match core.transcribe(&samples, "xx") {
        TranscribeOutcome::Failure(msg) => assert!(msg.contains("Unsupported language"), "{msg}"),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn join_rule_via_shared_c() {
    assert_eq!(
        join_words_json(r#"[{"text":"Hello,"},{"text":"world"}]"#).unwrap(),
        "Hello, world"
    );
    assert_eq!(
        join_words_json(
            r#"[{"text":"First"},{"text":"\n\n","join":true},{"text":"Second","join":true},{"text":"line"}]"#
        )
        .unwrap(),
        "First\n\nSecond line"
    );
    assert_eq!(
        join_words_json(r#"[{"text":"Bonjour","join":false},{"text":"!"}]"#).unwrap(),
        "Bonjour !"
    );
    assert!(join_words_json("not json").is_err());
    assert_eq!(join_words_json("[]").unwrap(), "");
}

fn fixture_manifest(base_url: &str, mutate: impl FnOnce(&mut Value)) -> Manifest {
    let mut value: Value = serde_json::from_str(tinytiro_core::catalog::EMBEDDED_MANIFEST).unwrap();
    value["base_url"] = json!(base_url);
    mutate(&mut value);
    Manifest::parse(&serde_json::to_string(&value).unwrap()).unwrap()
}

#[test]
fn install_pipeline_progress_verify_cancel_and_corrupt() {
    if !model_available("en-ru-uk.tzf.gz") {
        eprintln!("skipping install test: tinyasr/models/en-ru-uk.tzf.gz not present");
        return;
    }
    let dir = TempDir::new().unwrap();
    let models_src = root().join("tinyasr/models");
    let base_url = format!("file://{}", models_src.display());
    let manifest = fixture_manifest(&base_url, |_| {});
    let manifest_path = dir.path().join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap()).unwrap();

    // --- Happy path: shared files + one real pack, progress reported ---
    let data = dir.path().join("data");
    let models = dir.path().join("models");
    let mut core =
        Core::open_with_options(data.clone(), models.clone(), Some(manifest_path.clone()), false).unwrap();
    let progress_count = std::cell::Cell::new(0u32);
    let saw_progress = |done: u64, total: u64| {
        progress_count.set(progress_count.get() + 1);
        if total > 0 {
            assert!(done <= total + 1, "done {done} > total {total}");
        }
    };
    core.install_shared("silero-vad", Some(&saw_progress), None).unwrap();
    core.install_shared("tinypar", Some(&saw_progress), None).unwrap();
    core.install_shared("tinylid", Some(&saw_progress), None).unwrap();
    assert!(models.join("silero_vad.onnx").exists());
    assert!(models.join("tinypar.tpar").exists());
    assert!(models.join("tinylid.bin").exists());
    assert!(progress_count.get() > 0);

    let progress_count = std::cell::Cell::new(0u32);
    let pack_progress = |_done: u64, _total: u64| progress_count.set(progress_count.get() + 1);
    core.install_pack("en-ru-uk", false, Some(&pack_progress), None).unwrap();
    assert!(progress_count.get() > 0);
    assert!(models.join("en-ru-uk.tzf").exists());
    let leftovers: Vec<_> = std::fs::read_dir(&models)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('.') && n.ends_with(".partial"))
        .collect();
    assert!(leftovers.is_empty(), "partial files left behind: {leftovers:?}");
    let expected = std::fs::read_to_string(root().join("tests/expected/en-typical.txt")).unwrap();
    match core.transcribe(&clip("en-typical"), "en") {
        TranscribeOutcome::Success(text) => assert_eq!(text, expected),
        other => panic!("transcribe failed: {other:?}"),
    }

    // --- Cancellation cleans up partial/temp files ---
    let data2 = dir.path().join("data2");
    let models2 = dir.path().join("models2");
    let mut core2 =
        Core::open_with_options(data2, models2.clone(), Some(manifest_path.clone()), false).unwrap();
    core2.install_shared("silero-vad", None, None).unwrap();
    core2.install_shared("tinypar", None, None).unwrap();
    let cancel = Arc::new(AtomicBool::new(true));
    let cancel_ptr = cancel.clone();
    let err = core2
        .install_pack(
            "en-ru-uk",
            false,
            None,
            Some(&move || cancel_ptr.load(Ordering::Relaxed)),
        )
        .unwrap_err();
    assert!(err.cancelled, "expected cancelled, got {err:?}");
    assert!(!models2.join("en-ru-uk.tzf").exists());

    // Mid-download cancel after the first throttled progress tick.
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_ptr = cancel.clone();
    let err = core2
        .install_pack(
            "en-ru-uk",
            false,
            Some(&|done, _total| {
                if done > 0 {
                    cancel_ptr.store(true, Ordering::Relaxed);
                }
            }),
            Some(&move || cancel.load(Ordering::Relaxed)),
        )
        .unwrap_err();
    assert!(err.cancelled, "expected mid-download cancel, got {err:?}");
    for entry in std::fs::read_dir(&models2).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(
            !name.contains("en-ru-uk.tzf") || name == "en-ru-uk.tzf",
            "unexpected temp leftover {name}"
        );
        assert!(!name.starts_with(".en-ru-uk"), "partial/temp leftover {name}");
    }
    assert!(!models2.join("en-ru-uk.tzf").exists());

    // --- SHA-256 mismatch: archive rejected before unpack, no target left ---
    let bad_manifest = fixture_manifest(&base_url, |v| {
        for s in v["shared"].as_array_mut().unwrap() {
            if s["id"] == "tinypar" {
                s["archive_sha256"] = json!("0000000000000000000000000000000000000000000000000000000000000000");
            }
        }
    });
    let bad_manifest_path = dir.path().join("bad-sha-manifest.json");
    std::fs::write(&bad_manifest_path, serde_json::to_string_pretty(&bad_manifest).unwrap()).unwrap();
    let data3 = dir.path().join("data3");
    let models3 = dir.path().join("models3");
    let mut core3 =
        Core::open_with_options(data3, models3.clone(), Some(bad_manifest_path), false).unwrap();
    let err = core3.install_shared("tinypar", None, None).unwrap_err();
    assert!(err.message.contains("SHA-256 mismatch"), "unexpected: {err:?}");
    assert!(!models3.join("tinypar.tpar").exists());
    assert!(!models3.join(".tinypar.tpar.partial").exists());

    // --- SHA matches but unpacked archive is not a tinyasr pack: probe rejects ---
    let fixtures = dir.path().join("fixtures");
    std::fs::create_dir_all(&fixtures).unwrap();
    let garbage = b"this is not a tinyasr pack";
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    use std::io::Write;
    gz.write_all(garbage).unwrap();
    let gz_bytes = gz.finish().unwrap();
    std::fs::write(fixtures.join("en-ru-uk.tzf.gz"), &gz_bytes).unwrap();
    let gz_sha = {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(&gz_bytes);
        format!("{:x}", h.finalize())
    };
    let corrupt_manifest = fixture_manifest(&format!("file://{}", fixtures.display()), |v| {
        for p in v["packs"].as_array_mut().unwrap() {
            if p["id"] == "en-ru-uk" {
                p["archive_sha256"] = json!(gz_sha);
                p["archive_bytes"] = json!(gz_bytes.len() as u64);
                p["size_bytes"] = json!(garbage.len() as u64);
            }
        }
    });
    let corrupt_manifest_path = dir.path().join("corrupt-manifest.json");
    std::fs::write(&corrupt_manifest_path, serde_json::to_string_pretty(&corrupt_manifest).unwrap()).unwrap();
    let data4 = dir.path().join("data4");
    let models4 = dir.path().join("models4");
    std::fs::create_dir_all(&models4).unwrap();
    gunzip_file(&models_src.join("silero_vad.onnx.gz"), &models4.join("silero_vad.onnx"));
    gunzip_file(&models_src.join("tinypar.tpar.gz"), &models4.join("tinypar.tpar"));
    let mut core4 = Core::open_with_options(
        data4,
        models4.clone(),
        Some(corrupt_manifest_path),
        false,
    )
    .unwrap();
    let err = core4.install_pack("en-ru-uk", false, None, None).unwrap_err();
    assert!(
        err.message.contains("corrupt") || err.message.contains("verification"),
        "unexpected corrupt-pack error: {err:?}"
    );
    assert!(!models4.join("en-ru-uk.tzf").exists());
    assert!(!models4.join(".en-ru-uk.tzf.partial").exists());
    assert!(!models4.join(".en-ru-uk.tzf.unpack.tmp").exists());
}

#[test]
fn migration_reuses_verified_old_cache_and_keeps_english_default() {
    let old = tinytiro_core::core::old_models_dir();
    if !old.join("en-ru-uk.tzf").exists()
        || !old.join("silero_vad.onnx").exists()
        || !old.join("tinypar.tpar").exists()
    {
        eprintln!("skipping migration test: old model cache not present at {}", old.display());
        return;
    }
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let models = dir.path().join("models");
    let mut core = Core::open_with_options(data.clone(), models.clone(), None, true).unwrap();
    assert!(models.join("en-ru-uk.tzf").exists());
    assert!(models.join("silero_vad.onnx").exists());
    assert!(models.join("tinypar.tpar").exists());
    let cfg = Config::load(&data.join("config.json")).unwrap();
    assert_eq!(cfg.active, vec!["en"]);
    assert_eq!(cfg.current, "en");
    let expected = std::fs::read_to_string(root().join("tests/expected/en-typical.txt")).unwrap();
    match core.transcribe(&clip("en-typical"), "en") {
        TranscribeOutcome::Success(text) => assert_eq!(text, expected),
        other => panic!("migrated pack did not transcribe: {other:?}"),
    }
    // Second open is idempotent and does not re-copy (files remain valid).
    drop(core);
    let mut core2 = Core::open_with_options(data, models.clone(), None, true).unwrap();
    assert!(models.join("en-ru-uk.tzf").exists());
    assert!(matches!(core2.transcribe(&clip("en-short"), "en"), TranscribeOutcome::Success(_)));
}

#[test]
fn calibration_group_aggregation_with_mocked_vectors() {
    let catalog = Catalog::embedded().unwrap();
    // Serbian Cyrillic + Latin variants aggregate into one group.
    let codes: Vec<String> = ["sr", "sr_latn", "hr", "nospeech", "de"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let probs = [0.25, 0.35, 0.30, 0.05, 0.05];
    let ranked = aggregate_group_probs(&catalog, &codes, &probs);
    assert_eq!(ranked[0].0, "sr");
    assert!((ranked[0].1 - 0.6 / 0.95).abs() < 1e-4, "{ranked:?}");
    assert_eq!(ranked[1].0, "hr");
    assert!((ranked[1].1 - 0.3 / 0.95).abs() < 1e-4, "{ranked:?}");
    assert_eq!(ranked[2].0, "de");
    assert!((ranked[2].1 - 0.05 / 0.95).abs() < 1e-4, "{ranked:?}");

    // Turkish/Azerbaijani and Russian/Ukrainian close pairs keep their groups.
    let codes: Vec<String> = ["tr", "az", "ru", "uk"].iter().map(|s| s.to_string()).collect();
    let ranked = aggregate_group_probs(&catalog, &codes, &[0.55, 0.05, 0.10, 0.30]);
    assert_eq!(ranked[0].0, "tr");
    assert_eq!(ranked[1].0, "uk");
    assert_eq!(ranked[2].0, "ru");
    assert_eq!(ranked[3].0, "az");

    // Norwegian tinylid base code maps to the Bokmål/Nynorsk group primary.
    let codes = vec!["no".to_string()];
    let ranked = aggregate_group_probs(&catalog, &codes, &[1.0]);
    assert_eq!(ranked[0].0, "no");
    let primary = catalog.primary_for_group("no").unwrap();
    assert_eq!(primary.code, "no-Bokmål");

    // Chinese base / Arabic dialect variants aggregate to their groups.
    let codes: Vec<String> = ["zh", "ar-EG", "ar"].iter().map(|s| s.to_string()).collect();
    let ranked = aggregate_group_probs(&catalog, &codes, &[0.6, 0.25, 0.15]);
    assert_eq!(ranked[0].0, "zh");
    assert_eq!(ranked[1].0, "ar");
    assert!((ranked[0].1 - 0.6).abs() < 1e-4);
    assert!((ranked[1].1 - 0.4).abs() < 1e-4);
}

#[test]
fn calibration_real_tinylid_clips_and_crosscheck() {
    if !model_available("tinylid.bin.gz") || !model_available("silero_vad.onnx.gz") {
        eprintln!("skipping tinylid clip test: model archives not present");
        return;
    }
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let models = dir.path().join("models");
    std::fs::create_dir_all(&models).unwrap();
    gunzip_file(&root().join("tinyasr/models/tinylid.bin.gz"), &models.join("tinylid.bin"));
    gunzip_file(
        &root().join("tinyasr/models/silero_vad.onnx.gz"),
        &models.join("silero_vad.onnx"),
    );
    let core = Core::open_with_options(data, models.clone(), None, false).unwrap();
    let catalog = Catalog::embedded().unwrap();
    for (clip_name, expected_code) in [
        ("en-typical", "en"),
        ("fr-typical", "fr"),
        ("tr-typical", "tr"),
        ("es-typical", "es"),
        ("de-typical", "de"),
        ("it-typical", "it"),
    ] {
        let samples = clip(clip_name);
        let result = core
            .calibrate(&samples)
            .unwrap_or_else(|e| panic!("calibrate {clip_name}: {e}"));
        assert!(!result.candidates.is_empty());
        assert_eq!(result.candidates.len(), result.candidates.len().min(3));
        let top = &result.candidates[0];
        eprintln!(
            "calibrate {clip_name}: top={} p={:.3} sure={} candidates={:?}",
            top.code,
            top.p,
            result.sure,
            result
                .candidates
                .iter()
                .map(|c| format!("{}:{:.3}", c.code, c.p))
                .collect::<Vec<_>>()
        );
        assert_eq!(top.code, expected_code, "top candidate for {clip_name}");
        assert_eq!(top.pack, catalog.pack_for(expected_code).unwrap().id);
        assert!(result.sure, "expected confident calibration for {clip_name}");
        let (detected, p) = detect_cross_check(&models, &samples).expect("tinylid_detect cross-check");
        let detected_group = catalog
            .language(&detected)
            .map(|l| l.group.clone())
            .or_else(|| catalog.language(&detected.split('-').next().unwrap_or("")).map(|l| l.group.clone()));
        assert_eq!(
            detected_group.as_deref(),
            Some(top.group.as_str()),
            "tinylid_detect ({detected}, p={p:.3}) disagrees with aggregated ranking"
        );
    }

    // Silence / short noise yields a clean error, not a bogus language.
    let silence = clip("silence");
    assert!(core.calibrate(&silence).is_err());
}

#[test]
fn missing_shared_files_are_reported_clearly() {
    let dir = TempDir::new().unwrap();
    // Stage a real pack without tinypar: transcribe must say Paragraph model missing.
    if !old_has(&["en-ru-uk.tzf", "silero_vad.onnx"]) {
        eprintln!("skipping missing-paragraph test: real models not present");
        return;
    }
    let data = dir.path().join("data");
    let models = dir.path().join("models");
    std::fs::create_dir_all(&models).unwrap();
    let old = tinytiro_core::core::old_models_dir();
    let _ = std::fs::hard_link(old.join("en-ru-uk.tzf"), models.join("en-ru-uk.tzf"))
        .or_else(|_| std::fs::copy(old.join("en-ru-uk.tzf"), models.join("en-ru-uk.tzf")).map(|_| ()));
    let _ = std::fs::hard_link(old.join("silero_vad.onnx"), models.join("silero_vad.onnx"))
        .or_else(|_| std::fs::copy(old.join("silero_vad.onnx"), models.join("silero_vad.onnx")).map(|_| ()));
    let mut core = Core::open_with_options(data, models, None, false).unwrap();
    match core.transcribe(&clip("en-short"), "en") {
        TranscribeOutcome::Failure(msg) => {
            assert!(msg.contains("Paragraph model missing"), "message: {msg}")
        }
        other => panic!("expected paragraph error, got {other:?}"),
    }
}

fn old_has(files: &[&str]) -> bool {
    let old = tinytiro_core::core::old_models_dir();
    files.iter().all(|f| old.join(f).exists())
}

// Keep HashMap import used in future tests; harmless helper maps active names.
#[allow(dead_code)]
fn index_entries(core: &Core) -> HashMap<String, String> {
    core.active_entries()
        .into_iter()
        .map(|l| (l.code.clone(), l.name_en.clone()))
        .collect()
}
