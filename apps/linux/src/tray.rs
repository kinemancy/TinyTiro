//! StatusNotifierItem (SNI) tray via `ksni` with live `ksni::Handle` updates
//! and graceful fallback when D-Bus SNI watcher is absent (e.g. stock GNOME
//! without AppIndicator extension).

#![cfg(target_os = "linux")]

use std::sync::mpsc::Sender;
use tinytiro_desktop::hud::AppState;
use tinytiro_desktop::ipc::IpcCommand;
use tinytiro_desktop::platform::TrayService;

pub enum TrayAction {
    Ipc(IpcCommand),
    SelectLanguage(String),
    ManageLanguages,
    ToggleSounds,
    ToggleAutostart,
}

pub struct SniTray {
    state: AppState,
    current: String,
    active: Vec<(String, String)>,
    sounds: bool,
    autostart: bool,
    tx: Sender<TrayAction>,
}

pub struct LinuxTray {
    pub state: AppState,
    pub current: String,
    pub active: Vec<(String, String)>,
    pub sounds: bool,
    pub autostart: bool,
    action_tx: Option<Sender<TrayAction>>,
    handle: Option<ksni::Handle<SniTray>>,
}

impl ksni::Tray for SniTray {
    fn id(&self) -> String {
        "com.kinemancy.tinytiro".into()
    }

    fn icon_name(&self) -> String {
        match self.state {
            AppState::Idle => "audio-input-microphone".into(),
            AppState::Recording => "media-record".into(),
            AppState::Transcribing => "system-run".into(),
            AppState::Error => "dialog-error".into(),
        }
    }

    fn title(&self) -> String {
        format!("TinyTiro ({})", self.current.to_ascii_uppercase())
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let mut items: Vec<ksni::MenuItem<Self>> = vec![StandardItem {
            label: if self.state == AppState::Recording {
                "Stop Dictation".into()
            } else {
                "Start Dictation".into()
            },
            activate: Box::new(|this: &mut Self| {
                let _ = this.tx.send(TrayAction::Ipc(IpcCommand::Toggle));
            }),
            ..Default::default()
        }
        .into()];

        items.push(MenuItem::Separator);

        for (code, name) in &self.active {
            let code_owned = code.clone();
            let checked = *code == self.current;
            items.push(
                CheckmarkItem {
                    label: format!("{name} ({})", code.to_ascii_uppercase()),
                    checked,
                    activate: Box::new(move |this: &mut Self| {
                        let _ = this
                            .tx
                            .send(TrayAction::SelectLanguage(code_owned.clone()));
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(
            StandardItem {
                label: "Next Language".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayAction::Ipc(IpcCommand::NextLanguage));
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: "Manage Languages…".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayAction::ManageLanguages);
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(MenuItem::Separator);
        items.push(
            CheckmarkItem {
                label: "Play Feedback Sounds".into(),
                checked: self.sounds,
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayAction::ToggleSounds);
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            CheckmarkItem {
                label: "Launch at Login".into(),
                checked: self.autostart,
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayAction::ToggleAutostart);
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Quit TinyTiro".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayAction::Ipc(IpcCommand::Quit));
                }),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

impl LinuxTray {
    pub fn new(action_tx: Option<Sender<TrayAction>>, sounds: bool, autostart: bool) -> Self {
        Self {
            state: AppState::Idle,
            current: String::new(),
            active: Vec::new(),
            sounds,
            autostart,
            action_tx,
            handle: None,
        }
    }

    /// Attempts to register the StatusNotifierItem tray; stores the handle so
    /// subsequent state/language/settings updates push live to the tray menu.
    pub fn spawn_sni(&mut self) -> bool {
        let Some(tx) = self.action_tx.clone() else {
            return false;
        };
        let service = ksni::TrayService::new(SniTray {
            state: self.state,
            current: self.current.clone(),
            active: self.active.clone(),
            sounds: self.sounds,
            autostart: self.autostart,
            tx,
        });
        let handle = service.handle();
        service.spawn();
        self.handle = Some(handle);
        true
    }

    pub fn set_sounds(&mut self, sounds: bool) {
        self.sounds = sounds;
        if let Some(ref handle) = self.handle {
            handle.update(move |t| t.sounds = sounds);
        }
    }

    pub fn set_autostart(&mut self, autostart: bool) {
        self.autostart = autostart;
        if let Some(ref handle) = self.handle {
            handle.update(move |t| t.autostart = autostart);
        }
    }
}

impl TrayService for LinuxTray {
    fn set_state(&mut self, state: AppState) {
        self.state = state;
        if let Some(ref handle) = self.handle {
            handle.update(move |t| t.state = state);
        }
    }

    fn set_active_languages(&mut self, codes: &[(String, String)], current: &str) {
        self.active = codes.to_vec();
        self.current = current.to_string();
        if let Some(ref handle) = self.handle {
            let active = self.active.clone();
            let current = self.current.clone();
            handle.update(move |t| {
                t.active = active;
                t.current = current;
            });
        }
    }
}
