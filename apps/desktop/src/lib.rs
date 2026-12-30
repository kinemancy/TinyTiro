//! Shared cross-platform shell logic for TinyTiro's Windows and Linux Rust shells.
//!
//! Keeps platform-independent pieces in one tested crate:
//! - portable hotkey chord parsing, formatting, and OS conflict warnings
//! - audio downmix/resample helpers (arbitrary rate/channels -> 16 kHz mono f32)
//! - single-instance IPC JSON-line protocol
//! - N-aware HUD & language-cycle view model with debounce
//! - Language Manager & Calibration state machines (mirroring the macOS app)
//! - trait boundaries implemented natively by `apps/windows` and `apps/linux`

pub mod audio;
pub mod hotkey;
pub mod hud;
pub mod ipc;
pub mod manager;
pub mod platform;
