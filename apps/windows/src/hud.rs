//! Layered topmost no-activate DPI-aware HUD overlay window (Windows).
//! Shows `LANGUAGE:`, code badge, native name, and N-aware position indicator.

#![cfg(windows)]

use tinytiro_desktop::hud::{HudModel, HudPosition};
use tinytiro_desktop::platform::HudService;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetDC, ReleaseDC, SetBkMode,
    SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetSystemMetrics, RegisterClassW, SetLayeredWindowAttributes,
    SetWindowPos, ShowWindow, HWND_TOPMOST, LWA_ALPHA, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_HIDE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const HUD_CLASS: &str = "TinyTiroHudWindow";
const HUD_W: i32 = 280;
const HUD_H: i32 = 68;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct WinHud {
    hwnd: HWND,
    pub visible: bool,
    pub last: Option<HudModel>,
}

impl WinHud {
    pub fn new() -> Self {
        unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class_name = to_wide(HUD_CLASS);
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW);
            wc.hInstance = hinstance;
            wc.lpszClassName = class_name.as_ptr();
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                to_wide("TinyTiro HUD").as_ptr(),
                WS_POPUP,
                0,
                0,
                HUD_W,
                HUD_H,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );
            if !hwnd.is_null() {
                SetLayeredWindowAttributes(hwnd, 0, 230, LWA_ALPHA);
            }
            Self {
                hwnd,
                visible: false,
                last: None,
            }
        }
    }

    fn render(&self, model: &HudModel) {
        if self.hwnd.is_null() {
            return;
        }
        let pos_text = match &model.position {
            HudPosition::Dots { index, total } => (0..*total)
                .map(|i| if i == *index { "●" } else { "○" })
                .collect::<Vec<_>>()
                .join(" "),
            HudPosition::Counter { label } => label.clone(),
        };
        let line = format!(
            "{}\n{}  {}   {}",
            model.caption, model.code_badge, model.native_name, pos_text
        );
        unsafe {
            let hdc = GetDC(self.hwnd);
            if !hdc.is_null() {
                let rect = RECT {
                    left: 0,
                    top: 0,
                    right: HUD_W,
                    bottom: HUD_H,
                };
                let bg = CreateSolidBrush(0x0024201E);
                FillRect(hdc, &rect, bg);
                DeleteObject(bg);
                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, 0x00FFFFFF);
                let mut wide = to_wide(&line);
                DrawTextW(
                    hdc,
                    wide.as_mut_ptr(),
                    (wide.len() - 1) as i32,
                    &mut RECT {
                        left: 10,
                        top: 8,
                        right: HUD_W - 10,
                        bottom: HUD_H - 8,
                    },
                    DT_CENTER | DT_VCENTER,
                );
                let _ = DT_SINGLELINE;
                ReleaseDC(self.hwnd, hdc);
            }
        }
    }
}

impl HudService for WinHud {
    fn show(&mut self, model: &HudModel) {
        self.last = Some(model.clone());
        self.visible = true;
        if !self.hwnd.is_null() {
            unsafe {
                let sx = GetSystemMetrics(SM_CXSCREEN);
                let sy = GetSystemMetrics(SM_CYSCREEN);
                let x = (sx - HUD_W) / 2;
                let y = sy - HUD_H - 96;
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    HUD_W,
                    HUD_H,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            self.render(model);
        }
    }

    fn hide(&mut self) {
        self.visible = false;
        if !self.hwnd.is_null() {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for WinHud {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
