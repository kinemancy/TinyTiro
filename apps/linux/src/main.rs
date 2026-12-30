//! TinyTiro Linux shell.
//!
//! - X11: first-class global hotkeys (`XGrabKey`), `XTest` Ctrl+V paste,
//!   override-redirect HUD overlay, SNI tray (with fallback), libnotify.
//! - Wayland (documented limitations): user binds a DE
//!   shortcut to `tinytiro toggle` (IPC over `$XDG_RUNTIME_DIR/tinytiro.sock`),
//!   transcript stays on clipboard + notification to press Ctrl+V.

mod audio;
mod autostart;
mod ipc;
mod notify;
mod session;
mod tray;
mod ui;
mod x11;

fn main() {
    #[cfg(not(target_os = "linux"))]
    {
        eprintln!("tinytiro-linux is only supported on Linux (see docs/verification-linux.md).");
        std::process::exit(1);
    }

    #[cfg(target_os = "linux")]
    run_linux();
}

#[cfg(target_os = "linux")]
fn run_linux() {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::{Duration, Instant};
    use tinytiro_core::engine::TranscribeOutcome;
    use tinytiro_desktop::audio::meets_minimum_utterance;
    use tinytiro_desktop::hotkey::HotkeyChord;
    use tinytiro_desktop::hud::{AppState, DebouncedSync, HudModel, HUD_DISPLAY_DURATION};
    use tinytiro_desktop::ipc::{IpcCommand, IpcRequest, IpcResponse};
    use tinytiro_desktop::platform::{
        AutostartService, HotkeyService, HudService, Notifier, PasteService, TrayService,
    };

    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] != "--run" {
        let cmd = args[1].trim_start_matches('-');
        if let Ok(req) = IpcRequest::from_line(cmd) {
            match ipc::send_command(&req) {
                Ok(resp) => {
                    println!("{}", resp.to_line().trim());
                    return;
                }
                Err(e) => {
                    eprintln!("TinyTiro is not running ({e})");
                    std::process::exit(1);
                }
            }
        }
    }

    fn state_name(state: AppState) -> String {
        match state {
            AppState::Idle => "idle",
            AppState::Recording => "recording",
            AppState::Transcribing => "transcribing",
            AppState::Error => "error",
        }
        .to_string()
    }

    let kind = session::detect();
    let is_wayland = kind == session::SessionType::Wayland;
    eprintln!("[TinyTiro] linux session detected: {kind:?}");

    let core = match tinytiro_core::Core::open(None, None) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[TinyTiro] core init failed: {e}");
            std::process::exit(1);
        }
    };
    let initial_lang = core.config.current.clone();
    let initial_sounds = core.config.sounds;
    let initial_first_run = core.first_run;
    let toggle_str = core.config.hotkey_toggle.clone();
    let next_str = core.config.hotkey_next.clone();
    let core_rc = Rc::new(RefCell::new(core));

    let autostart = autostart::LinuxAutostart;
    let notifier = notify::LinuxNotifier;
    let (action_tx, action_rx) = mpsc::channel::<tray::TrayAction>();
    let mut tray_state = tray::LinuxTray::new(
        Some(action_tx.clone()),
        initial_sounds,
        autostart.is_enabled(),
    );

    let active_pairs = |c: &tinytiro_core::Core| -> Vec<(String, String)> {
        c.config
            .active
            .iter()
            .map(|code| {
                let name = c
                    .catalog
                    .language(code)
                    .map(|l| l.native_name.clone())
                    .unwrap_or_else(|| code.clone());
                (code.clone(), name)
            })
            .collect()
    };
    let ipc_snapshot = Arc::new(Mutex::new(("idle".to_string(), initial_lang)));
    let sync_snapshot = |c: &tinytiro_core::Core, st: AppState| {
        if let Ok(mut snap) = ipc_snapshot.lock() {
            *snap = (state_name(st), c.config.current.clone());
        }
    };
    {
        let c = core_rc.borrow();
        tray_state.set_active_languages(&active_pairs(&c), &c.config.current);
    }
    tray_state.spawn_sni();

    if initial_first_run {
        let _ = ui::open_language_manager_shared(Rc::clone(&core_rc), true, is_wayland);
        let c = core_rc.borrow();
        tray_state.set_active_languages(&active_pairs(&c), &c.config.current);
        sync_snapshot(&c, AppState::Idle);
    }

    let mut x11_backend = if !is_wayland {
        match x11::X11Backend::connect() {
            Ok(mut backend) => {
                let toggle_chord = HotkeyChord::parse(&toggle_str)
                    .unwrap_or_else(|_| HotkeyChord::parse("Ctrl+Alt+Space").unwrap());
                let next_chord = HotkeyChord::parse(&next_str)
                    .unwrap_or_else(|_| HotkeyChord::parse("Ctrl+Alt+Shift+Space").unwrap());
                if let Err(e) = backend.register_toggle(toggle_chord) {
                    notifier.notify("Hotkey conflict", &e);
                }
                if let Err(e) = backend.register_next_language(next_chord) {
                    notifier.notify("Hotkey conflict", &e);
                }
                Some(backend)
            }
            Err(e) => {
                eprintln!("[TinyTiro] X11 unavailable ({e}); continuing with IPC mode.");
                None
            }
        }
    } else {
        notifier.notify(
            "TinyTiro — Wayland mode",
            "Bind a desktop shortcut to `tinytiro toggle`. Transcripts copy to the clipboard.",
        );
        eprintln!(
            "[TinyTiro] Wayland mode: bind a desktop shortcut to `tinytiro toggle` \
             (IPC socket: {}). Transcripts are copied to the clipboard with a notification.",
            tinytiro_desktop::ipc::unix_socket_path().display()
        );
        None
    };

    let ipc_tx = action_tx.clone();
    let snap_for_ipc = Arc::clone(&ipc_snapshot);
    let ipc_handle = match ipc::spawn_server(move |req| {
        let cmd = req.command.clone();
        if cmd != IpcCommand::Status {
            let _ = ipc_tx.send(tray::TrayAction::Ipc(cmd));
        }
        let (st, lang) = snap_for_ipc
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| ("idle".into(), "en".into()));
        IpcResponse::ok(Some(st), Some(lang))
    }) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("[TinyTiro] IPC server failed: {e}");
            std::process::exit(1);
        }
    };

    let mut state = AppState::Idle;
    let mut capture: Option<audio::LinuxAudioCapture> = None;
    let mut hud_hide_at: Option<Instant> = None;
    let mut sync = DebouncedSync::default();

    let handle_toggle = |state: &mut AppState,
                         capture: &mut Option<audio::LinuxAudioCapture>,
                         x11_backend: &mut Option<x11::X11Backend>,
                         tray_state: &mut tray::LinuxTray| {
        match *state {
            AppState::Idle | AppState::Error => match audio::LinuxAudioCapture::start_default() {
                Ok(cap) => {
                    *capture = Some(cap);
                    *state = AppState::Recording;
                    tray_state.set_state(AppState::Recording);
                    sync_snapshot(&core_rc.borrow(), *state);
                }
                Err(e) => {
                    *state = AppState::Error;
                    tray_state.set_state(AppState::Error);
                    sync_snapshot(&core_rc.borrow(), *state);
                    notifier.notify("Microphone error", &e);
                }
            },
            AppState::Recording => {
                *state = AppState::Transcribing;
                tray_state.set_state(AppState::Transcribing);
                sync_snapshot(&core_rc.borrow(), *state);
                let samples = capture.take().map(|c| c.stop()).unwrap_or_default();
                if !meets_minimum_utterance(&samples) {
                    notifier.notify("No speech detected", "Speak for at least 0.3 seconds.");
                    *state = AppState::Idle;
                    tray_state.set_state(AppState::Idle);
                    sync_snapshot(&core_rc.borrow(), *state);
                    return;
                }
                let outcome = {
                    let mut c = core_rc.borrow_mut();
                    let lang = c.config.current.clone();
                    c.transcribe(&samples, &lang)
                };
                match outcome {
                    TranscribeOutcome::Success(text) => {
                        if let Some(ref mut backend) = x11_backend {
                            let res = backend.copy_and_paste(&text);
                            if let Some(note) = res.note {
                                notifier.notify("TinyTiro", &note);
                            }
                        } else {
                            match x11::copy_to_clipboard(&text, is_wayland) {
                                Ok(()) => notifier.notify(
                                    "TinyTiro",
                                    "Transcript on clipboard — press Ctrl+V",
                                ),
                                Err(e) => notifier.notify("Clipboard error", &e),
                            }
                        }
                        *state = AppState::Idle;
                        tray_state.set_state(AppState::Idle);
                        sync_snapshot(&core_rc.borrow(), *state);
                    }
                    TranscribeOutcome::NoSpeech => {
                        notifier.notify("No speech detected", "Nothing was copied.");
                        *state = AppState::Idle;
                        tray_state.set_state(AppState::Idle);
                        sync_snapshot(&core_rc.borrow(), *state);
                    }
                    TranscribeOutcome::Failure(msg) => {
                        notifier.notify("Transcription failed", &msg);
                        *state = AppState::Error;
                        tray_state.set_state(AppState::Error);
                        sync_snapshot(&core_rc.borrow(), *state);
                    }
                }
            }
            AppState::Transcribing => {}
        }
    };

    'event_loop: loop {
        let hotkey_event = x11_backend.as_ref().and_then(|b| b.poll_hotkey());
        if let Some(ev) = hotkey_event {
            match ev {
                x11::HotkeyEvent::Toggle => {
                    handle_toggle(&mut state, &mut capture, &mut x11_backend, &mut tray_state);
                }
                x11::HotkeyEvent::NextLanguage => {
                    if state == AppState::Idle {
                        let model_opt = {
                            let mut c = core_rc.borrow_mut();
                            if c.config.active.len() > 1 {
                                c.cycle_next().ok().map(|next| {
                                    let idx = c.config.active.iter().position(|x| x == &next).unwrap_or(0);
                                    let native = c
                                        .catalog
                                        .language(&next)
                                        .map(|l| l.native_name.clone())
                                        .unwrap_or_else(|| next.clone());
                                    let model =
                                        HudModel::build(&next, &native, idx, c.config.active.len());
                                    (next, model)
                                })
                            } else {
                                None
                            }
                        };
                        if let Some((next, model)) = model_opt {
                            if let Some(ref mut b) = x11_backend {
                                b.show(&model);
                            }
                            hud_hide_at = Some(Instant::now() + HUD_DISPLAY_DURATION);
                            sync.schedule(next, Instant::now());
                            let c = core_rc.borrow();
                            tray_state.set_active_languages(&active_pairs(&c), &c.config.current);
                            sync_snapshot(&c, state);
                        }
                    }
                }
            }
        }

        while let Ok(action) = action_rx.try_recv() {
            match action {
                tray::TrayAction::Ipc(IpcCommand::Toggle) => {
                    handle_toggle(&mut state, &mut capture, &mut x11_backend, &mut tray_state);
                }
                tray::TrayAction::Ipc(IpcCommand::Start) if state == AppState::Idle => {
                    handle_toggle(&mut state, &mut capture, &mut x11_backend, &mut tray_state);
                }
                tray::TrayAction::Ipc(IpcCommand::Stop) if state == AppState::Recording => {
                    handle_toggle(&mut state, &mut capture, &mut x11_backend, &mut tray_state);
                }
                tray::TrayAction::Ipc(IpcCommand::NextLanguage) => {
                    if state == AppState::Idle {
                        let next_opt = {
                            let mut c = core_rc.borrow_mut();
                            if c.config.active.len() > 1 {
                                c.cycle_next().ok()
                            } else {
                                None
                            }
                        };
                        if let Some(next) = next_opt {
                            sync.schedule(next, Instant::now());
                            let c = core_rc.borrow();
                            tray_state.set_active_languages(&active_pairs(&c), &c.config.current);
                            sync_snapshot(&c, state);
                        }
                    }
                }
                tray::TrayAction::Ipc(IpcCommand::Quit) => {
                    break 'event_loop;
                }
                tray::TrayAction::SelectLanguage(code) => {
                    let ok = core_rc.borrow_mut().set_current(&code).is_ok();
                    if ok {
                        sync.cancel();
                        let c = core_rc.borrow();
                        tray_state.set_active_languages(&active_pairs(&c), &c.config.current);
                        sync_snapshot(&c, state);
                    }
                }
                tray::TrayAction::ManageLanguages => {
                    if let Err(e) =
                        ui::open_language_manager_shared(Rc::clone(&core_rc), false, is_wayland)
                    {
                        notifier.notify("Manage Languages failed", &e);
                    }
                    let c = core_rc.borrow();
                    tray_state.set_active_languages(&active_pairs(&c), &c.config.current);
                    sync_snapshot(&c, state);
                }
                tray::TrayAction::ToggleSounds => {
                    let sounds = {
                        let mut c = core_rc.borrow_mut();
                        c.config.sounds = !c.config.sounds;
                        let _ = c.save_config();
                        c.config.sounds
                    };
                    tray_state.set_sounds(sounds);
                }
                tray::TrayAction::ToggleAutostart => {
                    let target = !autostart.is_enabled();
                    match autostart.set_enabled(target) {
                        Ok(()) => tray_state.set_autostart(target),
                        Err(e) => notifier.notify("Launch at Login failed", &e),
                    }
                }
                _ => {}
            }
        }

        if let Some(deadline) = hud_hide_at {
            if Instant::now() >= deadline {
                if let Some(ref mut b) = x11_backend {
                    b.hide();
                }
                hud_hide_at = None;
            }
        }

        let _ = sync.poll_ready(Instant::now());
        std::thread::sleep(Duration::from_millis(20));
    }

    ipc_handle.stop();
}
