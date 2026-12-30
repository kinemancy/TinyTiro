use crate::catalog::{Catalog, LanguageEntry, Manifest, Pack};
use crate::config::Config;
use crate::engine::{Engine, TranscribeOutcome};
use crate::lid::{self, CalibrationResult};
use crate::store::{self, CancelCb, InstallCtx, InstallError, ProgressCb};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub struct Core {
    pub catalog: Catalog,
    pub data_dir: PathBuf,
    pub models_dir: PathBuf,
    pub config_path: PathBuf,
    pub config: Config,
    pub engine: Engine,
    pub first_run: bool,
    pub(crate) downloading: HashSet<String>,
    pub(crate) corrupted: HashSet<String>,
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("TINYTIRO_DATA_DIR") {
        if !override_dir.is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    if cfg!(target_os = "macos") {
        return home_dir()
            .join("Library")
            .join("Application Support")
            .join("TinyTiro");
    }
    if cfg!(target_os = "windows") {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.is_empty() {
                return PathBuf::from(local).join("TinyTiro");
            }
        }
        return home_dir().join("AppData").join("Local").join("TinyTiro");
    }
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local").join("share"));
    base.join("tinytiro")
}

pub fn home_dir() -> PathBuf {
    if let Ok(h) = std::env::var("HOME") {
        if !h.is_empty() {
            return PathBuf::from(h);
        }
    }
    if let Ok(h) = std::env::var("USERPROFILE") {
        if !h.is_empty() {
            return PathBuf::from(h);
        }
    }
    PathBuf::from(".")
}

pub fn old_models_dir() -> PathBuf {
    home_dir().join(".local").join("share").join("tinyasr").join("models")
}

fn env_models_dir() -> Option<PathBuf> {
    let get = |k: &str| std::env::var(k).ok().filter(|s| !s.is_empty()).map(PathBuf::from);
    get("TINYTIRO_MODEL_DIR").or_else(|| get("TINYASR_MODEL_DIR"))
}

impl Core {
    pub fn open(data_dir_override: Option<PathBuf>, manifest_path: Option<PathBuf>) -> Result<Core, String> {
        let data_dir = data_dir_override.unwrap_or_else(default_data_dir);
        let models_dir = env_models_dir().unwrap_or_else(|| data_dir.join("models"));
        let migrate = std::env::var("TINYTIRO_NO_MIGRATE").ok().as_deref() != Some("1");
        Self::open_internal(data_dir, models_dir, manifest_path, migrate)
    }

    /// Testable initializer with explicit models dir and migration switch.
    pub fn open_with_options(
        data_dir: PathBuf,
        models_dir: PathBuf,
        manifest_path: Option<PathBuf>,
        migrate: bool,
    ) -> Result<Core, String> {
        Self::open_internal(data_dir, models_dir, manifest_path, migrate)
    }

    fn open_internal(
        data_dir: PathBuf,
        models_dir: PathBuf,
        manifest_path: Option<PathBuf>,
        migrate: bool,
    ) -> Result<Core, String> {
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| format!("could not create data dir {}: {e}", data_dir.display()))?;
        std::fs::create_dir_all(&models_dir)
            .map_err(|e| format!("could not create models dir {}: {e}", models_dir.display()))?;

        let manifest_override = manifest_path.or_else(|| {
            std::env::var("TINYTIRO_MANIFEST")
                .ok()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        });
        let manifest = match manifest_override {
            Some(p) => Manifest::load(&p)?,
            None => Manifest::embedded()?,
        };
        let catalog = Catalog::new(manifest, crate::catalog::embedded_languages()?);
        catalog.validate()?;

        let config_path = data_dir.join("config.json");
        let first_run = !config_path.exists();

        if first_run && migrate {
            let old = old_models_dir();
            match store::migrate_from_old_models(&models_dir, &catalog, &old) {
                Ok(migrated) => {
                    if !migrated.is_empty() {
                        Engine::log(&format!(
                            "migrated {} model file(s) from {}",
                            migrated.len(),
                            old.display()
                        ));
                    }
                }
                Err(e) => Engine::log(&format!("model migration incomplete: {e}")),
            }
        }

        let mut config = if config_path.exists() {
            Config::load(&config_path)?
        } else {
            Config::default_v1()
        };

        // Canonicalise active list and current against the catalogue.
        let mut seen = HashSet::new();
        let mut active: Vec<String> = Vec::new();
        for code in &config.active {
            if let Some(canon) = catalog.canonical_code(code) {
                if catalog.pack_for(&canon).is_some() && seen.insert(canon.clone()) {
                    active.push(canon);
                }
            }
        }
        if active.is_empty() {
            let fallback = if catalog.language("en").is_some() { "en".to_string() } else { catalog.languages[0].code.clone() };
            active.push(fallback);
        }
        config.active = active;
        let current_canon = catalog.canonical_code(&config.current);
        match current_canon {
            Some(c) if config.active.iter().any(|a| a.eq_ignore_ascii_case(&c)) => config.current = c,
            _ => config.current = config.active[0].clone(),
        }
        config.save(&config_path)?;

        let engine = Engine::new();
        Engine::log(&format!(
            "core initialized (data={}, models={}, threads={})",
            data_dir.display(),
            models_dir.display(),
            engine.threads()
        ));

        Ok(Core {
            catalog,
            data_dir,
            models_dir,
            config_path,
            config,
            engine,
            first_run,
            downloading: HashSet::new(),
            corrupted: HashSet::new(),
        })
    }

    pub fn save_config(&self) -> Result<(), String> {
        self.config.save(&self.config_path)
    }

    pub fn active_entries(&self) -> Vec<&LanguageEntry> {
        self.config
            .active
            .iter()
            .filter_map(|c| self.catalog.language(c))
            .collect()
    }

    pub fn pack_status(&self, pack: &Pack) -> &'static str {
        if self.downloading.contains(&pack.id) {
            "downloading"
        } else if self.corrupted.contains(&pack.id) {
            "corrupted"
        } else if self.models_dir.join(&pack.file).exists() {
            "installed"
        } else {
            "missing"
        }
    }

    pub fn shared_status(&self, file: &str) -> &'static str {
        if self.models_dir.join(file).exists() {
            "installed"
        } else {
            "missing"
        }
    }

    fn pack_json(&self, pack: &Pack) -> Value {
        let status = self.pack_status(pack);
        let installed = self.models_dir.join(&pack.file).exists();
        let active = self
            .config
            .active
            .iter()
            .any(|c| self.catalog.pack_for(c).map(|p| p.id == pack.id).unwrap_or(false));
        let mut v = json!({
            "id": pack.id,
            "file": pack.file,
            "archive": pack.archive,
            "archive_sha256": pack.archive_sha256,
            "archive_bytes": pack.archive_bytes,
            "size_bytes": pack.size_bytes,
            "languages": pack.languages,
            "status": status,
            "installed": installed,
            "installed_bytes": if installed { std::fs::metadata(self.models_dir.join(&pack.file)).map(|m| m.len()).unwrap_or(0) } else { 0 },
            "active": active,
        });
        if let Some(obj) = v.as_object_mut() {
            obj.insert("download_bytes".into(), json!(if status == "installed" { pack.size_bytes } else { 0 }));
        }
        v
    }

    pub fn catalog_json(&self) -> Value {
        let packs: Vec<Value> = self.catalog.manifest.packs.iter().map(|p| self.pack_json(p)).collect();
        let shared: Vec<Value> = self
            .catalog
            .manifest
            .shared
            .iter()
            .map(|s| {
                json!({
                    "id": s.id,
                    "file": s.file,
                    "archive": s.archive,
                    "archive_sha256": s.archive_sha256,
                    "archive_bytes": s.archive_bytes,
                    "size_bytes": s.size_bytes,
                    "status": self.shared_status(&s.file),
                    "installed": self.models_dir.join(&s.file).exists(),
                    "installed_bytes": if self.models_dir.join(&s.file).exists() {
                        std::fs::metadata(self.models_dir.join(&s.file)).map(|m| m.len()).unwrap_or(0)
                    } else { 0 },
                })
            })
            .collect();
        json!({
            "schema": 1,
            "manifest": self.catalog.manifest,
            "languages": self.catalog
                .languages
                .iter()
                .map(|l| self.language_json(l))
                .collect::<Vec<_>>(),
            "packs": packs,
            "shared": shared,
            "data_dir": self.data_dir.to_string_lossy(),
            "models_dir": self.models_dir.to_string_lossy(),
            "version": "0.1.0-dev",
            "tinyasr_version": unsafe { crate::ffi::tinyasr_version() },
        })
    }

    pub fn state_json(&self) -> Value {
        let active: Vec<Value> = self.active_entries().into_iter().map(|l| self.language_json(l)).collect();
        let current = self.catalog.language(&self.config.current).map(|l| self.language_json(l));
        json!({
            "config": self.config,
            "active": active,
            "current": current,
            "first_run": self.first_run,
        })
    }

    fn language_json(&self, l: &LanguageEntry) -> Value {
        let pack = self.catalog.pack_for(&l.code).map(|p| p.id.clone());
        json!({
            "code": l.code,
            "name_en": l.name_en,
            "native_name": l.native_name,
            "group": l.group,
            "primary": l.primary,
            "variant_label": l.variant_label,
            "pack": pack,
        })
    }

    pub fn set_active(&mut self, codes: &[String]) -> Result<(), String> {
        if codes.is_empty() {
            return Err("at least one active language is required".into());
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for code in codes {
            let canon = self
                .catalog
                .canonical_code(code)
                .ok_or_else(|| format!("unknown language code '{code}'"))?;
            if self.catalog.pack_for(&canon).is_none() {
                return Err(format!("no pack provides language '{canon}'"));
            }
            if seen.insert(canon.clone()) {
                out.push(canon);
            }
        }
        if out.is_empty() {
            return Err("at least one active language is required".into());
        }
        self.config.active = out;
        if !self.config.active.iter().any(|a| a == &self.config.current) {
            self.config.current = self.config.active[0].clone();
        }
        self.save_config()
    }

    pub fn set_current(&mut self, code: &str) -> Result<String, String> {
        let canon = self
            .catalog
            .canonical_code(code)
            .ok_or_else(|| format!("unknown language code '{code}'"))?;
        if !self.config.active.iter().any(|a| a == &canon) {
            return Err(format!("language '{canon}' is not active"));
        }
        self.config.current = canon.clone();
        self.save_config()?;
        Ok(canon)
    }

    pub fn cycle_next(&mut self) -> Result<String, String> {
        if self.config.active.len() <= 1 {
            return Ok(self.config.current.clone());
        }
        let idx = self
            .config
            .active
            .iter()
            .position(|c| c == &self.config.current)
            .unwrap_or(0);
        let next = self.config.active[(idx + 1) % self.config.active.len()].clone();
        self.config.current = next.clone();
        self.save_config()?;
        Ok(next)
    }

    pub fn update_config(&mut self, patch: &Value) -> Result<(), String> {
        let obj = patch.as_object().ok_or_else(|| "config patch must be a JSON object".to_string())?;
        if let Some(v) = obj.get("sounds") {
            self.config.sounds = v.as_bool().ok_or_else(|| "sounds must be boolean".to_string())?;
        }
        if let Some(v) = obj.get("launch_at_login") {
            self.config.launch_at_login = v
                .as_bool()
                .ok_or_else(|| "launch_at_login must be boolean".to_string())?;
        }
        if let Some(v) = obj.get("hotkey_toggle") {
            let s = v.as_str().ok_or_else(|| "hotkey_toggle must be a string".to_string())?;
            if s.trim().is_empty() {
                return Err("hotkey_toggle cannot be empty".into());
            }
            self.config.hotkey_toggle = s.to_string();
        }
        if let Some(v) = obj.get("hotkey_next") {
            let s = v.as_str().ok_or_else(|| "hotkey_next must be a string".to_string())?;
            if s.trim().is_empty() {
                return Err("hotkey_next cannot be empty".into());
            }
            self.config.hotkey_next = s.to_string();
        }
        if let Some(v) = obj.get("active") {
            let arr = v.as_array().ok_or_else(|| "active must be an array".to_string())?;
            let mut codes = Vec::new();
            for x in arr {
                codes.push(x.as_str().ok_or_else(|| "active codes must be strings".to_string())?.to_string());
            }
            self.set_active(&codes)?;
        }
        if let Some(v) = obj.get("current") {
            let s = v.as_str().ok_or_else(|| "current must be a string".to_string())?;
            self.set_current(s)?;
        }
        self.save_config()
    }

    pub fn install_pack(
        &mut self,
        id: &str,
        with_shared: bool,
        progress: ProgressCb,
        cancel: CancelCb,
    ) -> Result<(), InstallError> {
        let pack = self
            .catalog
            .manifest
            .pack(id)
            .cloned()
            .ok_or_else(|| InstallError::new(format!("unknown pack '{id}'")))?;
        if cancel.map(|f| f()).unwrap_or(false) {
            return Err(InstallError::cancelled());
        }
        self.downloading.insert(pack.id.clone());
        let result = (|| -> Result<(), InstallError> {
            if with_shared {
                let shared_items = self.catalog.manifest.shared.clone();
                for s in &shared_items {
                    if self.models_dir.join(&s.file).exists() {
                        continue;
                    }
                    let ctx = InstallCtx {
                        base_url: &self.catalog.manifest.base_url,
                        models_dir: &self.models_dir,
                        catalog: &self.catalog,
                        progress,
                        cancel,
                    };
                    store::install_shared(&ctx, s)?;
                }
            }
            let ctx = InstallCtx {
                base_url: &self.catalog.manifest.base_url,
                models_dir: &self.models_dir,
                catalog: &self.catalog,
                progress,
                cancel,
            };
            store::install_pack(&ctx, &pack)
        })();
        self.downloading.remove(&pack.id);
        match &result {
            Ok(()) => {
                self.corrupted.remove(&pack.id);
            }
            Err(e) => {
                if !e.cancelled {
                    Engine::log(&format!("install pack {} failed: {}", pack.id, e.message));
                }
            }
        }
        result
    }

    pub fn install_shared(
        &mut self,
        id: &str,
        progress: ProgressCb,
        cancel: CancelCb,
    ) -> Result<(), InstallError> {
        let shared = self
            .catalog
            .manifest
            .shared(id)
            .cloned()
            .ok_or_else(|| InstallError::new(format!("unknown shared file '{id}'")))?;
        if cancel.map(|f| f()).unwrap_or(false) {
            return Err(InstallError::cancelled());
        }
        self.downloading.insert(format!("shared:{id}"));
        let ctx = InstallCtx {
            base_url: &self.catalog.manifest.base_url,
            models_dir: &self.models_dir,
            catalog: &self.catalog,
            progress,
            cancel,
        };
        let result = store::install_shared(&ctx, &shared);
        self.downloading.remove(&format!("shared:{id}"));
        result
    }

    pub fn remove_pack(&mut self, id: &str) -> Result<bool, String> {
        let pack = self
            .catalog
            .manifest
            .pack(id)
            .cloned()
            .ok_or_else(|| format!("unknown pack '{id}'"))?;
        let active: Vec<String> = self
            .config
            .active
            .iter()
            .filter(|c| self.catalog.pack_for(c).map(|p| p.id == pack.id).unwrap_or(false))
            .cloned()
            .collect();
        if !active.is_empty() {
            return Err(format!(
                "pack '{id}' is still used by active language(s): {}",
                active.join(", ")
            ));
        }
        self.corrupted.remove(&pack.id);
        store::remove_pack_file(&self.models_dir, &pack)
    }

    /// Eagerly swap a warm engine to the pack for `code` when a pack is
    /// already resident (after the debounced cycle sync); stays lazy if no pack
    /// is loaded yet. Keeps one warm pack and frees the old one before loading.
    pub fn prepare_language(&mut self, code: &str) -> Result<(), String> {
        let canon = self
            .catalog
            .canonical_code(code)
            .ok_or_else(|| format!("Unsupported language '{code}'"))?;
        let pack = self
            .catalog
            .pack_for(&canon)
            .cloned()
            .ok_or_else(|| format!("No language pack provides '{canon}'"))?;
        if self.engine.loaded_pack().is_none() {
            return Ok(());
        }
        if self.engine.loaded_pack() == Some(pack.id.as_str()) {
            return Ok(());
        }
        match self.engine.load_pack(&pack, &self.models_dir, &canon) {
            Ok(()) => {
                self.corrupted.remove(&pack.id);
                Ok(())
            }
            Err(e) => {
                if self.models_dir.join(&pack.file).exists() {
                    self.corrupted.insert(pack.id.clone());
                }
                Err(e)
            }
        }
    }

    pub fn transcribe(&mut self, samples: &[f32], lang: &str) -> TranscribeOutcome {
        let outcome = self.engine.transcribe(&self.catalog, &self.models_dir, samples, lang);
        if let TranscribeOutcome::Failure(msg) = &outcome {
            if let Some(pack) = self.catalog.pack_for(lang) {
                let exists = self.models_dir.join(&pack.file).exists();
                if exists
                    && (msg.contains("missing or corrupt")
                        || msg.contains("Could not load tinypar paragraph model"))
                {
                    self.corrupted.insert(pack.id.clone());
                }
            }
        }
        outcome
    }

    pub fn calibrate(&self, pcm: &[f32]) -> Result<CalibrationResult, String> {
        lid::calibrate(&self.catalog, &self.models_dir, pcm)
    }

    pub fn pack_path(&self, pack: &Pack) -> PathBuf {
        self.models_dir.join(&pack.file)
    }

    pub fn data_dir_exists(path: &Path) -> bool {
        path.exists()
    }
}
