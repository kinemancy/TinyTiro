//! Launch-at-login via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//! Off by default; only changed when the user explicitly toggles it.

#![cfg(windows)]

use tinytiro_desktop::platform::AutostartService;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};

pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const VALUE_NAME: &str = "TinyTiro";

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct WinAutostart;

impl AutostartService for WinAutostart {
    fn is_enabled(&self) -> bool {
        let subkey = to_wide(RUN_KEY);
        let value = to_wide(VALUE_NAME);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return false;
            }
            let mut ty: u32 = 0;
            let mut size: u32 = 0;
            let status = RegQueryValueExW(
                hkey,
                value.as_ptr(),
                std::ptr::null(),
                &mut ty,
                std::ptr::null_mut(),
                &mut size,
            );
            RegCloseKey(hkey);
            status == ERROR_SUCCESS && ty == REG_SZ && size > 0
        }
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        let subkey = to_wide(RUN_KEY);
        let value = to_wide(VALUE_NAME);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            let status =
                RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey);
            if status != ERROR_SUCCESS {
                return Err(format!("RegOpenKeyExW failed (code {status})"));
            }
            let result = if enabled {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("current_exe failed: {e}"))?;
                let cmd = format!("\"{}\"", exe.display());
                let wide = to_wide(&cmd);
                let byte_len = (wide.len() * std::mem::size_of::<u16>()) as u32;
                let st = RegSetValueExW(
                    hkey,
                    value.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr() as *const u8,
                    byte_len,
                );
                if st == ERROR_SUCCESS {
                    Ok(())
                } else {
                    Err(format!("RegSetValueExW failed (code {st})"))
                }
            } else {
                let st = RegDeleteValueW(hkey, value.as_ptr());
                // Ignore ERROR_FILE_NOT_FOUND (2) when already disabled.
                if st == ERROR_SUCCESS || st == 2 {
                    Ok(())
                } else {
                    Err(format!("RegDeleteValueW failed (code {st})"))
                }
            };
            RegCloseKey(hkey);
            result
        }
    }
}
