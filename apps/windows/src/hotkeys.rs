//! Win32 `RegisterHotKey` implementation (defaults: Ctrl+Alt+Space / Ctrl+Alt+Shift+Space).
//! Avoids Alt+Space (system window menu) and Ctrl+Space (IME).

#![cfg(windows)]

use tinytiro_desktop::hotkey::{HotkeyChord, Key, TargetOs};
use tinytiro_desktop::platform::HotkeyService;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    VK_BACK, VK_ESCAPE, VK_F1, VK_RETURN, VK_SPACE, VK_TAB,
};

pub const HOTKEY_ID_TOGGLE: i32 = 1;
pub const HOTKEY_ID_NEXT_LANG: i32 = 2;

pub struct WinHotkeys {
    registered: Vec<i32>,
}

impl WinHotkeys {
    pub fn new() -> Self {
        Self {
            registered: Vec::new(),
        }
    }

    fn register(&mut self, id: i32, chord: HotkeyChord) -> Result<(), String> {
        if let Some(warning) = chord.conflict_warning(TargetOs::Windows) {
            return Err(warning.to_string());
        }
        let mut mods = MOD_NOREPEAT;
        if chord.mods.ctrl {
            mods |= MOD_CONTROL;
        }
        if chord.mods.alt {
            mods |= MOD_ALT;
        }
        if chord.mods.shift {
            mods |= MOD_SHIFT;
        }
        if chord.mods.super_key {
            mods |= MOD_WIN;
        }
        let vk = key_to_vk(chord.key);
        let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), id, mods, vk) };
        if ok == 0 {
            return Err(format!(
                "could not register {} (already in use by another app?)",
                chord.format_for(TargetOs::Windows)
            ));
        }
        self.registered.push(id);
        Ok(())
    }
}

fn key_to_vk(key: Key) -> u32 {
    match key {
        Key::Space => VK_SPACE as u32,
        Key::Enter => VK_RETURN as u32,
        Key::Tab => VK_TAB as u32,
        Key::Escape => VK_ESCAPE as u32,
        Key::Backspace => VK_BACK as u32,
        Key::Letter(c) => c as u32,
        Key::Digit(c) => c as u32,
        Key::Function(n) => VK_F1 as u32 + (n.saturating_sub(1)) as u32,
    }
}

impl HotkeyService for WinHotkeys {
    fn register_toggle(&mut self, chord: HotkeyChord) -> Result<(), String> {
        self.register(HOTKEY_ID_TOGGLE, chord)
    }

    fn register_next_language(&mut self, chord: HotkeyChord) -> Result<(), String> {
        self.register(HOTKEY_ID_NEXT_LANG, chord)
    }

    fn unregister_all(&mut self) {
        for id in self.registered.drain(..) {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), id);
            }
        }
    }
}

impl Drop for WinHotkeys {
    fn drop(&mut self) {
        self.unregister_all();
    }
}
