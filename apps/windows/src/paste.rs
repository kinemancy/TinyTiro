//! Win32 Unicode clipboard write (retained) + `SendInput` Ctrl+V.
//! Detects UIPI / elevated foreground window failure and keeps text on clipboard.

#![cfg(windows)]

use tinytiro_desktop::platform::{PasteResult, PasteService};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_V,
};

const CF_UNICODETEXT: u32 = 13;

pub struct WinPaster;

impl WinPaster {
    fn set_clipboard_unicode(text: &str) -> Result<(), String> {
        let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = utf16.len() * std::mem::size_of::<u16>();
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err("OpenClipboard failed".into());
            }
            EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if hmem.is_null() {
                CloseClipboard();
                return Err("GlobalAlloc failed".into());
            }
            let dst = GlobalLock(hmem) as *mut u16;
            if dst.is_null() {
                CloseClipboard();
                return Err("GlobalLock failed".into());
            }
            std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
            GlobalUnlock(hmem);
            let res = SetClipboardData(CF_UNICODETEXT, hmem);
            CloseClipboard();
            if res.is_null() {
                return Err("SetClipboardData failed".into());
            }
        }
        Ok(())
    }

    fn send_ctrl_v() -> bool {
        let make_key = |vk: u16, flags: u32| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs = [
            make_key(VK_CONTROL, 0),
            make_key(VK_V, 0),
            make_key(VK_V, KEYEVENTF_KEYUP),
            make_key(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            )
        };
        sent as usize == inputs.len()
    }
}

impl PasteService for WinPaster {
    fn copy_and_paste(&mut self, text: &str) -> PasteResult {
        if let Err(e) = Self::set_clipboard_unicode(text) {
            return PasteResult {
                pasted: false,
                clipboard_retained: false,
                note: Some(format!("Clipboard failed: {e}")),
            };
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        if Self::send_ctrl_v() {
            PasteResult {
                pasted: true,
                clipboard_retained: true,
                note: None,
            }
        } else {
            PasteResult {
                pasted: false,
                clipboard_retained: true,
                note: Some(
                    "Paste blocked (possibly an elevated/admin window). Transcript is on your clipboard."
                        .into(),
                ),
            }
        }
    }
}
