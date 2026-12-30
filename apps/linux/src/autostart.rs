//! XDG autostart `.desktop` entry (`~/.config/autostart/tinytiro.desktop`).
//! Off by default; only created when toggled on by the user.

#![cfg(target_os = "linux")]

use std::path::PathBuf;
use tinytiro_desktop::platform::AutostartService;

pub struct LinuxAutostart;

impl LinuxAutostart {
    fn desktop_path() -> PathBuf {
        let base = std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| tinytiro_core::core::home_dir().join(".config"));
        base.join("autostart").join("tinytiro.desktop")
    }
}

impl AutostartService for LinuxAutostart {
    fn is_enabled(&self) -> bool {
        Self::desktop_path().exists()
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        let path = Self::desktop_path();
        if !enabled {
            if path.exists() {
                std::fs::remove_file(&path)
                    .map_err(|e| format!("remove {}: {e}", path.display()))?;
            }
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        let content = "\
[Desktop Entry]
Type=Application
Name=TinyTiro
Comment=Local hotkey dictation over tinyasr
Exec=tinytiro-linux
Terminal=false
Categories=Utility;Accessibility;
";
        std::fs::write(&path, content).map_err(|e| format!("write {}: {e}", path.display()))
    }
}
