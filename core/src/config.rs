use serde::{Deserialize, Serialize};
use std::path::Path;

pub const CONFIG_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub schema: u32,
    pub active: Vec<String>,
    pub current: String,
    pub hotkey_toggle: String,
    pub hotkey_next: String,
    pub sounds: bool,
    pub launch_at_login: bool,
}

pub fn default_hotkeys() -> (String, String) {
    if cfg!(target_os = "macos") {
        ("Option+Space".to_string(), "Option+Shift+Space".to_string())
    } else {
        ("Ctrl+Alt+Space".to_string(), "Ctrl+Alt+Shift+Space".to_string())
    }
}

impl Config {
    pub fn default_v1() -> Config {
        let (hotkey_toggle, hotkey_next) = default_hotkeys();
        Config {
            schema: CONFIG_SCHEMA,
            active: vec!["en".into()],
            current: "en".into(),
            hotkey_toggle,
            hotkey_next,
            sounds: true,
            launch_at_login: false,
        }
    }

    pub fn load(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("could not read config {}: {e}", path.display()))?;
        let mut cfg: Config =
            serde_json::from_str(&text).map_err(|e| format!("invalid config JSON: {e}"))?;
        if cfg.schema != CONFIG_SCHEMA {
            // Future schema migration hook; schema 1 is current.
            return Err(format!("unsupported config schema {} (expected {})", cfg.schema, CONFIG_SCHEMA));
        }
        let (def_toggle, def_next) = default_hotkeys();
        if cfg.hotkey_toggle.is_empty() {
            cfg.hotkey_toggle = def_toggle;
        }
        if cfg.hotkey_next.is_empty() {
            cfg.hotkey_next = def_next;
        }
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| format!("serialize config: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, format!("{text}\n"))
            .map_err(|e| format!("write config temp {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("replace config {}: {e}", path.display()))?;
        Ok(())
    }
}
