//! Trait boundaries implemented natively by `apps/windows` (Win32) and
//! `apps/linux` (X11 + Wayland). Core never captures audio, grabs global
//! hotkeys, pastes, draws UI, or stores transcripts.

use crate::hotkey::HotkeyChord;
use crate::hud::{AppState, HudModel};

#[derive(Debug, Clone)]
pub struct PasteResult {
    pub pasted: bool,
    pub clipboard_retained: bool,
    pub note: Option<String>,
}

pub trait HotkeyService {
    fn register_toggle(&mut self, chord: HotkeyChord) -> Result<(), String>;
    fn register_next_language(&mut self, chord: HotkeyChord) -> Result<(), String>;
    fn unregister_all(&mut self);
}

pub trait PasteService {
    /// Always leaves `text` on the clipboard, even if synthetic paste is blocked.
    fn copy_and_paste(&mut self, text: &str) -> PasteResult;
}

pub trait HudService {
    fn show(&mut self, model: &HudModel);
    fn hide(&mut self);
}

pub trait TrayService {
    fn set_state(&mut self, state: AppState);
    fn set_active_languages(&mut self, codes: &[(String, String)], current: &str);
}

pub trait Notifier {
    fn notify(&self, title: &str, body: &str);
}

pub trait AutostartService {
    fn is_enabled(&self) -> bool;
    fn set_enabled(&self, enabled: bool) -> Result<(), String>;
}
