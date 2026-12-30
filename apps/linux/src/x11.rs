//! X11 backend (`x11rb`): `XGrabKey` global hotkeys, `XTest` Ctrl+V paste,
//! clipboard copy (retaining transcript), and override-redirect HUD overlay.

#![cfg(target_os = "linux")]

use std::io::Write;
use std::process::{Command, Stdio};
use tinytiro_desktop::hotkey::{HotkeyChord, Key};
use tinytiro_desktop::hud::{HudModel, HudPosition};
use tinytiro_desktop::platform::{HotkeyService, HudService, PasteResult, PasteService};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ChangeGCAux, ChangeWindowAttributesAux, ConnectionExt, CreateGCAux, CreateWindowAux,
    GrabMode, Keycode, Keysym, ModMask, Window, WindowClass, COPY_DEPTH_FROM_PARENT,
};
use x11rb::protocol::xtest::ConnectionExt as XTestExt;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapperExt;

const HUD_W: u16 = 300;
const HUD_H: u16 = 64;
const KEY_PRESS_EVENT: u8 = 2;
const KEY_RELEASE_EVENT: u8 = 3;

// X11 keysyms (Latin-1 / misc)
const XK_SPACE: Keysym = 0x0020;
const XK_RETURN: Keysym = 0xFF0D;
const XK_TAB: Keysym = 0xFF09;
const XK_ESCAPE: Keysym = 0xFF1B;
const XK_BACKSPACE: Keysym = 0xFF08;
const XK_F1: Keysym = 0xFFBE;
const XK_CONTROL_L: Keysym = 0xFFE3;
const XK_V: Keysym = 0x0076;

pub enum HotkeyEvent {
    Toggle,
    NextLanguage,
}

pub struct X11Backend {
    conn: RustConnection,
    screen_num: usize,
    root: Window,
    screen_w: u16,
    screen_h: u16,
    toggle_grab: Option<(Keycode, ModMask)>,
    next_grab: Option<(Keycode, ModMask)>,
    hud_win: Option<Window>,
    hud_gc: Option<u32>,
    pub last_hud: Option<HudModel>,
}

impl X11Backend {
    pub fn connect() -> Result<Self, String> {
        let (conn, screen_num) =
            RustConnection::connect(None).map_err(|e| format!("X11 connect failed: {e}"))?;
        let screen = &conn.setup().roots[screen_num];
        let root = screen.root;
        let screen_w = screen.width_in_pixels;
        let screen_h = screen.height_in_pixels;
        Ok(Self {
            conn,
            screen_num,
            root,
            screen_w,
            screen_h,
            toggle_grab: None,
            next_grab: None,
            hud_win: None,
            hud_gc: None,
            last_hud: None,
        })
    }

    fn key_to_keysym(key: Key) -> Keysym {
        match key {
            Key::Space => XK_SPACE,
            Key::Enter => XK_RETURN,
            Key::Tab => XK_TAB,
            Key::Escape => XK_ESCAPE,
            Key::Backspace => XK_BACKSPACE,
            Key::Letter(c) => c.to_ascii_lowercase() as Keysym,
            Key::Digit(c) => c as Keysym,
            Key::Function(n) => XK_F1 + (n.saturating_sub(1)) as Keysym,
        }
    }

    fn chord_to_mask(chord: HotkeyChord) -> ModMask {
        let mut mask = ModMask::default();
        if chord.mods.ctrl {
            mask |= ModMask::CONTROL;
        }
        if chord.mods.alt {
            mask |= ModMask::M1;
        }
        if chord.mods.shift {
            mask |= ModMask::SHIFT;
        }
        if chord.mods.super_key {
            mask |= ModMask::M4;
        }
        mask
    }

    fn find_keycode(&self, keysym: Keysym) -> Result<Keycode, String> {
        let setup = self.conn.setup();
        let min = setup.min_keycode;
        let max = setup.max_keycode;
        let count = max.saturating_sub(min) + 1;
        let reply = self
            .conn
            .get_keyboard_mapping(min, count)
            .map_err(|e| format!("get_keyboard_mapping: {e}"))?
            .reply()
            .map_err(|e| format!("keyboard mapping reply: {e}"))?;
        let per = reply.keysyms_per_keycode as usize;
        for (i, chunk) in reply.keysyms.chunks_exact(per).enumerate() {
            if chunk.iter().any(|&ks| ks == keysym) {
                return Ok(min + i as u8);
            }
        }
        Err(format!("no X11 keycode found for keysym 0x{keysym:x}"))
    }

    fn grab(&self, chord: HotkeyChord) -> Result<(Keycode, ModMask), String> {
        let keycode = self.find_keycode(Self::key_to_keysym(chord.key))?;
        let base_mask = Self::chord_to_mask(chord);
        // Grab with Lock (CapsLock) and M2 (NumLock) variants so shortcuts work regardless of lock state.
        let lock_variants = [
            ModMask::default(),
            ModMask::LOCK,
            ModMask::M2,
            ModMask::LOCK | ModMask::M2,
        ];
        for extra in lock_variants {
            self.conn
                .grab_key(
                    false,
                    self.root,
                    base_mask | extra,
                    keycode,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .map_err(|e| format!("grab_key: {e}"))?;
        }
        self.conn.flush().map_err(|e| format!("X11 flush: {e}"))?;
        Ok((keycode, base_mask))
    }

    fn ungrab(&self, keycode: Keycode, base_mask: ModMask) {
        let lock_variants = [
            ModMask::default(),
            ModMask::LOCK,
            ModMask::M2,
            ModMask::LOCK | ModMask::M2,
        ];
        for extra in lock_variants {
            let _ = self.conn.ungrab_key(keycode, self.root, base_mask | extra);
        }
        let _ = self.conn.flush();
    }

    /// Non-blocking poll for a grabbed hotkey press.
    pub fn poll_hotkey(&self) -> Option<HotkeyEvent> {
        let strip_locks = |m: u16| -> u16 { m & !(u16::from(ModMask::LOCK) | u16::from(ModMask::M2)) };
        while let Ok(Some(ev)) = self.conn.poll_for_event() {
            if let Event::KeyPress(kp) = ev {
                let state = strip_locks(kp.state.into());
                if let Some((kc, mask)) = self.toggle_grab {
                    if kp.detail == kc && state == u16::from(mask) {
                        return Some(HotkeyEvent::Toggle);
                    }
                }
                if let Some((kc, mask)) = self.next_grab {
                    if kp.detail == kc && state == u16::from(mask) {
                        return Some(HotkeyEvent::NextLanguage);
                    }
                }
            }
        }
        None
    }

    fn ensure_hud(&mut self) -> Result<(Window, u32), String> {
        if let (Some(w), Some(gc)) = (self.hud_win, self.hud_gc) {
            return Ok((w, gc));
        }
        let screen = &self.conn.setup().roots[self.screen_num];
        let win = self.conn.generate_id().map_err(|e| e.to_string())?;
        let gc = self.conn.generate_id().map_err(|e| e.to_string())?;
        let x = ((self.screen_w.saturating_sub(HUD_W)) / 2) as i16;
        let y = self.screen_h.saturating_sub(HUD_H + 96) as i16;
        let aux = CreateWindowAux::new()
            .override_redirect(1)
            .background_pixel(0x001E2024);
        self.conn
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                win,
                self.root,
                x,
                y,
                HUD_W,
                HUD_H,
                0,
                WindowClass::INPUT_OUTPUT,
                screen.root_visual,
                &aux,
            )
            .map_err(|e| format!("create HUD window: {e}"))?;
        let gc_aux = CreateGCAux::new()
            .foreground(0x00FFFFFF)
            .background(0x001E2024);
        self.conn
            .create_gc(gc, win, &gc_aux)
            .map_err(|e| format!("create HUD GC: {e}"))?;
        let _ = self.conn.change_window_attributes(
            win,
            &ChangeWindowAttributesAux::new().override_redirect(1),
        );
        self.hud_win = Some(win);
        self.hud_gc = Some(gc);
        Ok((win, gc))
    }

    fn send_ctrl_v(&self) -> Result<(), String> {
        let ctrl = self.find_keycode(XK_CONTROL_L)?;
        let v = self.find_keycode(XK_V)?;
        for (ev, code) in [
            (KEY_PRESS_EVENT, ctrl),
            (KEY_PRESS_EVENT, v),
            (KEY_RELEASE_EVENT, v),
            (KEY_RELEASE_EVENT, ctrl),
        ] {
            self.conn
                .xtest_fake_input(ev, code, 0, self.root, 0, 0, 0)
                .map_err(|e| format!("xtest_fake_input: {e}"))?;
        }
        self.conn.flush().map_err(|e| format!("X11 flush: {e}"))?;
        Ok(())
    }
}

/// Copies text to clipboard using `wl-copy` (Wayland) or `xclip`/`xsel` (X11),
/// retaining the transcript on the clipboard.
pub fn copy_to_clipboard(text: &str, wayland: bool) -> Result<(), String> {
    let candidates: &[(&str, &[&str])] = if wayland {
        &[("wl-copy", &[])]
    } else {
        &[
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ]
    };
    for (bin, args) in candidates {
        if let Ok(mut child) = Command::new(bin)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                return Ok(());
            }
        }
    }
    Err(if wayland {
        "Install `wl-copy` (wl-clipboard) for Wayland clipboard support.".into()
    } else {
        "Install `xclip` or `xsel` for X11 clipboard support.".into()
    })
}

impl HotkeyService for X11Backend {
    fn register_toggle(&mut self, chord: HotkeyChord) -> Result<(), String> {
        let g = self.grab(chord)?;
        self.toggle_grab = Some(g);
        Ok(())
    }

    fn register_next_language(&mut self, chord: HotkeyChord) -> Result<(), String> {
        let g = self.grab(chord)?;
        self.next_grab = Some(g);
        Ok(())
    }

    fn unregister_all(&mut self) {
        if let Some((kc, mask)) = self.toggle_grab.take() {
            self.ungrab(kc, mask);
        }
        if let Some((kc, mask)) = self.next_grab.take() {
            self.ungrab(kc, mask);
        }
    }
}

impl PasteService for X11Backend {
    fn copy_and_paste(&mut self, text: &str) -> PasteResult {
        if let Err(e) = copy_to_clipboard(text, false) {
            return PasteResult {
                pasted: false,
                clipboard_retained: false,
                note: Some(e),
            };
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        match self.send_ctrl_v() {
            Ok(()) => PasteResult {
                pasted: true,
                clipboard_retained: true,
                note: None,
            },
            Err(e) => PasteResult {
                pasted: false,
                clipboard_retained: true,
                note: Some(format!(
                    "Transcript on clipboard — press Ctrl+V ({e})"
                )),
            },
        }
    }
}

impl HudService for X11Backend {
    fn show(&mut self, model: &HudModel) {
        self.last_hud = Some(model.clone());
        if let Ok((win, gc)) = self.ensure_hud() {
            let pos_text = match &model.position {
                HudPosition::Dots { index, total } => format!("{}/{}", index + 1, total),
                HudPosition::Counter { label } => label.clone(),
            };
            let line = format!("{}  {}  {}", model.caption, model.code_badge, pos_text);
            let _ = self.conn.map_window(win);
            let _ = self.conn.clear_area(false, win, 0, 0, HUD_W, HUD_H);
            let _ = self.conn.change_gc(gc, &ChangeGCAux::new().foreground(0x00FFFFFF));
            let _ = self.conn.image_text8(win, gc, 16, 38, line.as_bytes());
            let _ = self.conn.flush();
        }
    }

    fn hide(&mut self) {
        if let Some(win) = self.hud_win {
            let _ = self.conn.unmap_window(win);
            let _ = self.conn.flush();
        }
    }
}

impl Drop for X11Backend {
    fn drop(&mut self) {
        self.unregister_all();
        if let Some(win) = self.hud_win.take() {
            let _ = self.conn.destroy_window(win);
        }
        let _ = self.conn.flush();
    }
}
