//! Portable hotkey chord parsing, formatting, and platform conflict checks.
//!
//! Stored in `config.json` as strings like `"Ctrl+Alt+Space"`,
//! `"Ctrl+Alt+Shift+Space"`, `"Option+Space"`, `"Option+Shift+Space"`.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
}

impl Modifiers {
    pub fn is_empty(&self) -> bool {
        !self.ctrl && !self.alt && !self.shift && !self.super_key
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Key {
    Space,
    Enter,
    Tab,
    Escape,
    Backspace,
    Letter(char), // uppercase ASCII A..=Z
    Digit(char),  // ASCII 0..=9
    Function(u8), // 1..=24
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyChord {
    pub mods: Modifiers,
    pub key: Key,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    Linux,
    MacOs,
}

impl HotkeyChord {
    pub fn parse(input: &str) -> Result<HotkeyChord, String> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err("hotkey chord cannot be empty".into());
        }
        let mut mods = Modifiers::default();
        let mut key: Option<Key> = None;

        for raw_part in trimmed.split('+') {
            let part = raw_part.trim();
            if part.is_empty() {
                return Err(format!("invalid hotkey chord '{trimmed}': empty token"));
            }
            let lower = part.to_ascii_lowercase();
            match lower.as_str() {
                "ctrl" | "control" => mods.ctrl = true,
                "alt" | "option" | "opt" => mods.alt = true,
                "shift" => mods.shift = true,
                "super" | "meta" | "win" | "cmd" | "command" => mods.super_key = true,
                _ => {
                    if key.is_some() {
                        return Err(format!("invalid hotkey chord '{trimmed}': multiple keys"));
                    }
                    key = Some(parse_key(part)?);
                }
            }
        }

        let key = key.ok_or_else(|| format!("invalid hotkey chord '{trimmed}': missing key"))?;
        if mods.is_empty() {
            return Err(format!(
                "hotkey chord '{trimmed}' requires at least one modifier"
            ));
        }
        Ok(HotkeyChord { mods, key })
    }

    pub fn format_for(&self, os: TargetOs) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.mods.ctrl {
            parts.push("Ctrl".into());
        }
        if self.mods.alt {
            parts.push(if os == TargetOs::MacOs {
                "Option".into()
            } else {
                "Alt".into()
            });
        }
        if self.mods.shift {
            parts.push("Shift".into());
        }
        if self.mods.super_key {
            parts.push(match os {
                TargetOs::MacOs => "Cmd".into(),
                TargetOs::Windows => "Win".into(),
                TargetOs::Linux => "Super".into(),
            });
        }
        parts.push(match self.key {
            Key::Space => "Space".into(),
            Key::Enter => "Enter".into(),
            Key::Tab => "Tab".into(),
            Key::Escape => "Escape".into(),
            Key::Backspace => "Backspace".into(),
            Key::Letter(c) => c.to_string(),
            Key::Digit(c) => c.to_string(),
            Key::Function(n) => format!("F{n}"),
        });
        parts.join("+")
    }

    /// Returns a user-facing warning if the chord is commonly reserved by the OS or IME.
    pub fn conflict_warning(&self, os: TargetOs) -> Option<&'static str> {
        match (os, self.mods, self.key) {
            (
                TargetOs::Windows,
                Modifiers {
                    ctrl: false,
                    alt: true,
                    shift: false,
                    super_key: false,
                },
                Key::Space,
            ) => Some("Alt+Space opens the Windows system window menu; use Ctrl+Alt+Space instead."),
            (
                TargetOs::Windows,
                Modifiers {
                    ctrl: false,
                    alt: true,
                    shift: false,
                    super_key: false,
                },
                Key::Tab,
            ) => Some("Alt+Tab is reserved by Windows for task switching."),
            (
                _,
                Modifiers {
                    ctrl: true,
                    alt: false,
                    shift: false,
                    super_key: false,
                },
                Key::Space,
            ) => Some("Ctrl+Space often conflicts with IME / input-method switching."),
            _ => None,
        }
    }
}

impl fmt::Display for HotkeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_for(TargetOs::Linux))
    }
}

fn parse_key(part: &str) -> Result<Key, String> {
    let lower = part.to_ascii_lowercase();
    match lower.as_str() {
        "space" => return Ok(Key::Space),
        "enter" | "return" => return Ok(Key::Enter),
        "tab" => return Ok(Key::Tab),
        "esc" | "escape" => return Ok(Key::Escape),
        "backspace" => return Ok(Key::Backspace),
        _ => {}
    }
    if lower.starts_with('f') && lower.len() >= 2 {
        if let Ok(n) = lower[1..].parse::<u8>() {
            if (1..=24).contains(&n) {
                return Ok(Key::Function(n));
            }
        }
    }
    let mut chars = part.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        if ch.is_ascii_alphabetic() {
            return Ok(Key::Letter(ch.to_ascii_uppercase()));
        }
        if ch.is_ascii_digit() {
            return Ok(Key::Digit(ch));
        }
    }
    Err(format!("unsupported hotkey key '{part}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_defaults() {
        let win = HotkeyChord::parse("Ctrl+Alt+Space").unwrap();
        assert_eq!(win.format_for(TargetOs::Windows), "Ctrl+Alt+Space");
        assert_eq!(win.format_for(TargetOs::MacOs), "Ctrl+Option+Space");
        assert!(win.conflict_warning(TargetOs::Windows).is_none());

        let next = HotkeyChord::parse("Ctrl+Alt+Shift+Space").unwrap();
        assert!(next.mods.ctrl && next.mods.alt && next.mods.shift);
        assert_eq!(next.key, Key::Space);

        let mac = HotkeyChord::parse("Option+Shift+Space").unwrap();
        assert_eq!(mac.format_for(TargetOs::MacOs), "Option+Shift+Space");
        assert_eq!(mac.format_for(TargetOs::Linux), "Alt+Shift+Space");
    }

    #[test]
    fn rejects_invalid_chords() {
        assert!(HotkeyChord::parse("").is_err());
        assert!(HotkeyChord::parse("Space").is_err());
        assert!(HotkeyChord::parse("Ctrl+Alt").is_err());
        assert!(HotkeyChord::parse("Ctrl+A+B").is_err());
        assert!(HotkeyChord::parse("Ctrl+Unknown").is_err());
    }

    #[test]
    fn flags_reserved_windows_chords() {
        let alt_space = HotkeyChord::parse("Alt+Space").unwrap();
        assert!(alt_space.conflict_warning(TargetOs::Windows).is_some());
        let ctrl_space = HotkeyChord::parse("Ctrl+Space").unwrap();
        assert!(ctrl_space.conflict_warning(TargetOs::Windows).is_some());
        assert!(ctrl_space.conflict_warning(TargetOs::Linux).is_some());
    }
}
