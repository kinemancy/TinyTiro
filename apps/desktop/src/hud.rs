//! N-aware HUD and language-cycle controller model.

use std::time::{Duration, Instant};

pub const HUD_CAPTION: &str = "LANGUAGE:";
pub const MAX_DOTS: usize = 5;
pub const CYCLE_DEBOUNCE: Duration = Duration::from_millis(250);
pub const HUD_DISPLAY_DURATION: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    Idle,
    Recording,
    Transcribing,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HudPosition {
    Dots { index: usize, total: usize },
    Counter { label: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudModel {
    pub caption: &'static str,
    pub code_badge: String,
    pub native_name: String,
    pub position: HudPosition,
}

impl HudModel {
    pub fn build(code: &str, native_name: &str, index: usize, total: usize) -> Self {
        let badge = code
            .split(['-', '_'])
            .next()
            .unwrap_or(code)
            .to_ascii_uppercase();
        let position = if total <= MAX_DOTS {
            HudPosition::Dots {
                index: index.min(total.saturating_sub(1)),
                total,
            }
        } else {
            HudPosition::Counter {
                label: format!("{}/{}", index + 1, total),
            }
        };
        HudModel {
            caption: HUD_CAPTION,
            code_badge: badge,
            native_name: native_name.to_string(),
            position,
        }
    }
}

/// Coalesces rapid language-cycle presses so intermediate packs are never loaded.
#[derive(Debug, Default)]
pub struct DebouncedSync {
    pending: Option<(String, Instant)>,
}

impl DebouncedSync {
    pub fn schedule(&mut self, code: String, now: Instant) {
        self.pending = Some((code, now + CYCLE_DEBOUNCE));
    }

    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// Returns the final code to sync if the debounce window has elapsed.
    pub fn poll_ready(&mut self, now: Instant) -> Option<String> {
        match &self.pending {
            Some((_, due)) if now >= *due => self.pending.take().map(|(c, _)| c),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_uses_dots_up_to_5_and_counter_beyond() {
        let h3 = HudModel::build("tr", "Türkçe", 1, 3);
        assert_eq!(h3.caption, "LANGUAGE:");
        assert_eq!(h3.code_badge, "TR");
        assert_eq!(h3.position, HudPosition::Dots { index: 1, total: 3 });

        let h5 = HudModel::build("zh-Hans", "简体中文", 4, 5);
        assert_eq!(h5.code_badge, "ZH");
        assert_eq!(h5.position, HudPosition::Dots { index: 4, total: 5 });

        let h6 = HudModel::build("de", "Deutsch", 1, 6);
        assert_eq!(
            h6.position,
            HudPosition::Counter {
                label: "2/6".into()
            }
        );
    }

    #[test]
    fn rapid_presses_coalesce_to_final_code() {
        let t0 = Instant::now();
        let mut sync = DebouncedSync::default();
        sync.schedule("tr".into(), t0);
        sync.schedule("fr".into(), t0 + Duration::from_millis(50));
        sync.schedule("en".into(), t0 + Duration::from_millis(100));
        assert!(sync.poll_ready(t0 + Duration::from_millis(200)).is_none());
        assert_eq!(
            sync.poll_ready(t0 + Duration::from_millis(360)),
            Some("en".into())
        );
        assert!(sync.poll_ready(t0 + Duration::from_millis(500)).is_none());
    }
}
