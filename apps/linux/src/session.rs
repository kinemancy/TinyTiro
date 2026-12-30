//! Detect X11 vs Wayland desktop session.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionType {
    X11,
    Wayland,
    Unknown,
}

pub fn detect() -> SessionType {
    if let Ok(st) = std::env::var("XDG_SESSION_TYPE") {
        match st.to_ascii_lowercase().as_str() {
            "wayland" => return SessionType::Wayland,
            "x11" => return SessionType::X11,
            _ => {}
        }
    }
    if std::env::var("WAYLAND_DISPLAY")
        .map(|s| !s.is_empty())
        .unwrap_or(false)
    {
        return SessionType::Wayland;
    }
    if std::env::var("DISPLAY")
        .map(|s| !s.is_empty())
        .unwrap_or(false)
    {
        return SessionType::X11;
    }
    SessionType::Unknown
}
