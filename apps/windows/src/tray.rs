//! Win32 system tray (`Shell_NotifyIconW`) + balloon notifications + popup menu.

#![cfg(windows)]

use tinytiro_desktop::hud::AppState;
use tinytiro_desktop::platform::{Notifier, TrayService};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, NIIF_INFO,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, SetForegroundWindow, TrackPopupMenu,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
};

pub const WM_APP_TRAY: u32 = 0x8001; // WM_APP + 1
pub const MENU_TOGGLE: usize = 1001;
pub const MENU_MANAGE_LANGS: usize = 1002;
pub const MENU_NEXT_LANG: usize = 1003;
pub const MENU_SOUNDS: usize = 1004;
pub const MENU_AUTOSTART: usize = 1005;
pub const MENU_QUIT: usize = 1006;
pub const MENU_LANG_BASE: usize = 2000;

fn copy_wide(dst: &mut [u16], s: &str) {
    dst.fill(0);
    for (i, ch) in s.encode_utf16().take(dst.len() - 1).enumerate() {
        dst[i] = ch;
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct WinTray {
    hwnd: HWND,
    pub state: AppState,
    pub current: String,
    pub active: Vec<(String, String)>,
    added: bool,
}

impl WinTray {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            state: AppState::Idle,
            current: String::new(),
            active: Vec::new(),
            added: false,
        }
    }

    pub fn install(&mut self) {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_APP_TRAY;
        copy_wide(&mut nid.szTip, &self.tooltip());
        unsafe {
            self.added = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
        }
    }

    pub fn update_tooltip(&self) {
        if !self.added {
            return;
        }
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_TIP;
        copy_wide(&mut nid.szTip, &self.tooltip());
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn show_context_menu(&self, sounds: bool, autostart: bool) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let toggle_label = if self.state == AppState::Recording {
                "Stop Dictation"
            } else {
                "Start Dictation"
            };
            AppendMenuW(menu, MF_STRING, MENU_TOGGLE, to_wide(toggle_label).as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            for (idx, (code, name)) in self.active.iter().enumerate() {
                let flags = MF_STRING | if *code == self.current { MF_CHECKED } else { 0 };
                let label = format!("{name} ({})", code.to_ascii_uppercase());
                AppendMenuW(menu, flags, MENU_LANG_BASE + idx, to_wide(&label).as_ptr());
            }
            AppendMenuW(menu, MF_STRING, MENU_NEXT_LANG, to_wide("Next Language").as_ptr());
            AppendMenuW(menu, MF_STRING, MENU_MANAGE_LANGS, to_wide("Manage Languages…").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(
                menu,
                MF_STRING | if sounds { MF_CHECKED } else { 0 },
                MENU_SOUNDS,
                to_wide("Play Feedback Sounds").as_ptr(),
            );
            AppendMenuW(
                menu,
                MF_STRING | if autostart { MF_CHECKED } else { 0 },
                MENU_AUTOSTART,
                to_wide("Launch at Login").as_ptr(),
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, MENU_QUIT, to_wide("Quit TinyTiro").as_ptr());

            let mut pt = std::mem::zeroed();
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd);
            TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
        }
    }

    pub fn tooltip(&self) -> String {
        let state = match self.state {
            AppState::Idle => "Idle",
            AppState::Recording => "Recording",
            AppState::Transcribing => "Transcribing",
            AppState::Error => "Error",
        };
        format!("TinyTiro — {state} ({})", self.current.to_ascii_uppercase())
    }
}

impl TrayService for WinTray {
    fn set_state(&mut self, state: AppState) {
        self.state = state;
        self.update_tooltip();
    }

    fn set_active_languages(&mut self, codes: &[(String, String)], current: &str) {
        self.active = codes.to_vec();
        self.current = current.to_string();
        self.update_tooltip();
    }
}

impl Notifier for WinTray {
    fn notify(&self, title: &str, body: &str) {
        if !self.added {
            eprintln!("[TinyTiro] notify: {title} — {body}");
            return;
        }
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO;
        copy_wide(&mut nid.szInfoTitle, title);
        copy_wide(&mut nid.szInfo, body);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }
}

impl Drop for WinTray {
    fn drop(&mut self) {
        if self.added {
            let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &nid);
            }
        }
    }
}
