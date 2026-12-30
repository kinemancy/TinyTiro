//! Desktop notifications via `notify-send` (works on both X11 and Wayland).

#![cfg(target_os = "linux")]

use std::process::Command;
use tinytiro_desktop::platform::Notifier;

pub struct LinuxNotifier;

impl Notifier for LinuxNotifier {
    fn notify(&self, title: &str, body: &str) {
        let _ = Command::new("notify-send")
            .args(["-a", "TinyTiro", title, body])
            .status();
    }
}
