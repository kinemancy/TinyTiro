//! TinyTiro Windows shell.
//!
//! Shares all language/store/config/transcription/calibration logic with
//! `tinytiro-core`, all hotkey/audio/IPC/HUD/manager view-models with
//! `tinytiro-desktop`, and UI definitions in `apps/desktop/ui/*.slint`.

mod audio;
mod autostart;
mod cpu;
mod hotkeys;
mod hud;
mod ipc;
mod paste;
mod tray;
mod ui;

fn main() {
    #[cfg(not(windows))]
    {
        eprintln!("tinytiro-windows is only supported on Windows (see docs/verification-windows.md).");
        std::process::exit(1);
    }

    #[cfg(windows)]
    run_windows();
}

#[cfg(windows)]
fn run_windows() {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;
    use tinytiro_core::engine::TranscribeOutcome;
    use tinytiro_desktop::audio::meets_minimum_utterance;
    use tinytiro_desktop::hotkey::HotkeyChord;
    use tinytiro_desktop::hud::{AppState, DebouncedSync, HudModel, CYCLE_DEBOUNCE, HUD_DISPLAY_DURATION};
    use tinytiro_desktop::ipc::{IpcCommand, IpcRequest, IpcResponse};
    use tinytiro_desktop::platform::{AutostartService, HotkeyService, HudService, Notifier, PasteService, TrayService};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer,
        PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, TranslateMessage,
        MSG, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
    };

    const WM_APP_IPC: u32 = 0x8002; // WM_APP + 2
    const TIMER_HUD_HIDE: usize = 1;
    const TIMER_CYCLE_SYNC: usize = 2;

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

    let report = cpu::check_cpu();
    eprintln!(
        "[TinyTiro] windows startup: logical_cpus={} avx2={} sse42={}",
        report.logical_cpus, report.has_avx2, report.has_sse42
    );
    if !report.has_avx2 {
        eprintln!("[TinyTiro] warning: AVX2 not detected; verify tinyasr SIMD baseline on this CPU.");
    }

    let core = match tinytiro_core::Core::open(None, None) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[TinyTiro] core init failed: {e}");
            std::process::exit(1);
        }
    };

    struct App {
        hwnd: HWND,
        core: Rc<RefCell<tinytiro_core::Core>>,
        state: AppState,
        capture: Option<audio::WinAudioCapture>,
        tray: tray::WinTray,
        hud: hud::WinHud,
        paster: paste::WinPaster,
        autostart: autostart::WinAutostart,
        sync: DebouncedSync,
        ipc_snapshot: Arc<Mutex<(String, String)>>,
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

    impl App {
        fn sync_ipc_snapshot(&self) {
            let lang = self.core.borrow().config.current.clone();
            if let Ok(mut snap) = self.ipc_snapshot.lock() {
                *snap = (state_name(self.state), lang);
            }
        }

        fn set_state(&mut self, state: AppState) {
            self.state = state;
            self.tray.set_state(state);
            self.sync_ipc_snapshot();
        }

        fn refresh_tray_langs(&mut self) {
            let (items, current) = {
                let core = self.core.borrow();
                let items: Vec<(String, String)> = core
                    .config
                    .active
                    .iter()
                    .map(|c| {
                        let name = core
                            .catalog
                            .language(c)
                            .map(|l| l.native_name.clone())
                            .unwrap_or_else(|| c.clone());
                        (c.clone(), name)
                    })
                    .collect();
                (items, core.config.current.clone())
            };
            self.tray.set_active_languages(&items, &current);
            self.sync_ipc_snapshot();
        }

        fn toggle_dictation(&mut self) {
            match self.state {
                AppState::Idle | AppState::Error => match audio::WinAudioCapture::start_default() {
                    Ok(cap) => {
                        self.capture = Some(cap);
                        self.set_state(AppState::Recording);
                    }
                    Err(e) => {
                        self.set_state(AppState::Error);
                        self.tray.notify("Microphone error", &e);
                    }
                },
                AppState::Recording => {
                    self.set_state(AppState::Transcribing);
                    let samples = self.capture.take().map(|c| c.stop()).unwrap_or_default();
                    if !meets_minimum_utterance(&samples) {
                        self.tray.notify("No speech detected", "Speak for at least 0.3 seconds.");
                        self.set_state(AppState::Idle);
                        return;
                    }
                    let outcome = {
                        let mut core = self.core.borrow_mut();
                        let lang = core.config.current.clone();
                        core.transcribe(&samples, &lang)
                    };
                    match outcome {
                        TranscribeOutcome::Success(text) => {
                            let res = self.paster.copy_and_paste(&text);
                            if let Some(note) = res.note {
                                self.tray.notify("TinyTiro", &note);
                            }
                            self.set_state(AppState::Idle);
                        }
                        TranscribeOutcome::NoSpeech => {
                            self.tray.notify("No speech detected", "Nothing was pasted.");
                            self.set_state(AppState::Idle);
                        }
                        TranscribeOutcome::Failure(msg) => {
                            self.tray.notify("Transcription failed", &msg);
                            self.set_state(AppState::Error);
                        }
                    }
                }
                AppState::Transcribing => {
                    // Ignore presses while transcribing (v1 invariant).
                }
            }
        }

        fn cycle_language(&mut self) {
            if self.state != AppState::Idle {
                return;
            }
            let model_opt = {
                let mut core = self.core.borrow_mut();
                if core.config.active.len() <= 1 {
                    return;
                }
                core.cycle_next().ok().map(|next| {
                    let idx = core
                        .config
                        .active
                        .iter()
                        .position(|c| c == &next)
                        .unwrap_or(0);
                    let native = core
                        .catalog
                        .language(&next)
                        .map(|l| l.native_name.clone())
                        .unwrap_or_else(|| next.clone());
                    let model = HudModel::build(&next, &native, idx, core.config.active.len());
                    (next, model)
                })
            };
            if let Some((next, model)) = model_opt {
                self.hud.show(&model);
                self.refresh_tray_langs();
                self.sync.schedule(next, Instant::now());
                unsafe {
                    SetTimer(self.hwnd, TIMER_HUD_HIDE, HUD_DISPLAY_DURATION.as_millis() as u32, None);
                    SetTimer(self.hwnd, TIMER_CYCLE_SYNC, CYCLE_DEBOUNCE.as_millis() as u32, None);
                }
            }
        }
    }

    thread_local! {
        static APP: RefCell<Option<Rc<RefCell<App>>>> = const { RefCell::new(None) };
        static IPC_QUEUE: RefCell<Option<Arc<Mutex<Vec<IpcCommand>>>>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_HOTKEY => {
                APP.with(|cell| {
                    if let Some(app_rc) = cell.borrow().as_ref() {
                        let mut app = app_rc.borrow_mut();
                        if wparam as i32 == hotkeys::HOTKEY_ID_TOGGLE {
                            app.toggle_dictation();
                        } else if wparam as i32 == hotkeys::HOTKEY_ID_NEXT_LANG {
                            app.cycle_language();
                        }
                    }
                });
                0
            }
            tray::WM_APP_TRAY => {
                if lparam as u32 == WM_RBUTTONUP {
                    APP.with(|cell| {
                        if let Some(app_rc) = cell.borrow().as_ref() {
                            let app = app_rc.borrow();
                            let sounds = app.core.borrow().config.sounds;
                            app.tray.show_context_menu(
                                sounds,
                                app.autostart.is_enabled(),
                            );
                        }
                    });
                }
                0
            }
            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                APP.with(|cell| {
                    if let Some(app_rc) = cell.borrow().as_ref() {
                        let mut app = app_rc.borrow_mut();
                        match id {
                            tray::MENU_TOGGLE => app.toggle_dictation(),
                            tray::MENU_NEXT_LANG => app.cycle_language(),
                            tray::MENU_SOUNDS => {
                                let mut c = app.core.borrow_mut();
                                c.config.sounds = !c.config.sounds;
                                let _ = c.save_config();
                            }
                            tray::MENU_AUTOSTART => {
                                let target = !app.autostart.is_enabled();
                                if let Err(e) = app.autostart.set_enabled(target) {
                                    app.tray.notify("Launch at Login failed", &e);
                                }
                            }
                            tray::MENU_MANAGE_LANGS => {
                                let core_rc = Rc::clone(&app.core);
                                if let Err(e) = ui::open_language_manager(core_rc, false) {
                                    app.tray.notify("Manage Languages failed", &e);
                                }
                                app.refresh_tray_langs();
                            }
                            tray::MENU_QUIT => {
                                PostQuitMessage(0);
                            }
                            x if x >= tray::MENU_LANG_BASE => {
                                let idx = x - tray::MENU_LANG_BASE;
                                let selected = app.core.borrow().config.active.get(idx).cloned();
                                if let Some(code) = selected {
                                    if app.core.borrow_mut().set_current(&code).is_ok() {
                                        app.sync.cancel();
                                        app.refresh_tray_langs();
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                });
                0
            }
            WM_APP_IPC => {
                let cmds: Vec<IpcCommand> = IPC_QUEUE.with(|q| {
                    q.borrow()
                        .as_ref()
                        .map(|arc| std::mem::take(&mut *arc.lock().unwrap()))
                        .unwrap_or_default()
                });
                APP.with(|cell| {
                    if let Some(app_rc) = cell.borrow().as_ref() {
                        let mut app = app_rc.borrow_mut();
                        for cmd in cmds {
                            match cmd {
                                IpcCommand::Toggle => app.toggle_dictation(),
                                IpcCommand::Start if app.state == AppState::Idle => {
                                    app.toggle_dictation()
                                }
                                IpcCommand::Stop if app.state == AppState::Recording => {
                                    app.toggle_dictation()
                                }
                                IpcCommand::NextLanguage => app.cycle_language(),
                                IpcCommand::Quit => PostQuitMessage(0),
                                _ => {}
                            }
                        }
                    }
                });
                0
            }
            WM_TIMER => {
                APP.with(|cell| {
                    if let Some(app_rc) = cell.borrow().as_ref() {
                        let mut app = app_rc.borrow_mut();
                        if wparam == TIMER_HUD_HIDE {
                            app.hud.hide();
                            KillTimer(hwnd, TIMER_HUD_HIDE);
                        } else if wparam == TIMER_CYCLE_SYNC {
                            if let Some(_code) = app.sync.poll_ready(Instant::now()) {
                                // Model loads lazily on next dictation; single warm pack invariant.
                                KillTimer(hwnd, TIMER_CYCLE_SYNC);
                            }
                        }
                    }
                });
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name: Vec<u16> = "TinyTiroMsgWindow"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = hinstance;
        wc.lpszClassName = class_name.as_ptr();
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );

        let initial_lang = core.config.current.clone();
        let initial_first_run = core.first_run;
        let toggle_str = core.config.hotkey_toggle.clone();
        let next_str = core.config.hotkey_next.clone();
        let core_rc = Rc::new(RefCell::new(core));
        let ipc_snapshot = Arc::new(Mutex::new(("idle".to_string(), initial_lang)));

        let mut tray = tray::WinTray::new(hwnd);
        tray.install();
        let mut app = App {
            hwnd,
            core: Rc::clone(&core_rc),
            state: AppState::Idle,
            capture: None,
            tray,
            hud: hud::WinHud::new(),
            paster: paste::WinPaster,
            autostart: autostart::WinAutostart,
            sync: DebouncedSync::default(),
            ipc_snapshot: Arc::clone(&ipc_snapshot),
        };
        app.refresh_tray_langs();

        if initial_first_run {
            let _ = ui::open_language_manager(Rc::clone(&core_rc), true);
            app.refresh_tray_langs();
        }

        let mut hk = hotkeys::WinHotkeys::new();
        let toggle_chord = HotkeyChord::parse(&toggle_str)
            .unwrap_or_else(|_| HotkeyChord::parse("Ctrl+Alt+Space").unwrap());
        let next_chord = HotkeyChord::parse(&next_str)
            .unwrap_or_else(|_| HotkeyChord::parse("Ctrl+Alt+Shift+Space").unwrap());
        if let Err(e) = hk.register_toggle(toggle_chord) {
            app.tray.notify("Hotkey conflict", &e);
        }
        if let Err(e) = hk.register_next_language(next_chord) {
            app.tray.notify("Hotkey conflict", &e);
        }

        let queue = Arc::new(Mutex::new(Vec::<IpcCommand>::new()));
        let queue_for_ipc = Arc::clone(&queue);
        let hwnd_addr = hwnd as usize;
        let snap_for_ipc = Arc::clone(&ipc_snapshot);
        let ipc_handle = ipc::spawn_server(move |req| {
            let cmd = req.command.clone();
            if cmd != IpcCommand::Status {
                if let Ok(mut q) = queue_for_ipc.lock() {
                    q.push(cmd);
                }
                unsafe {
                    PostMessageW(hwnd_addr as HWND, WM_APP_IPC, 0, 0);
                }
            }
            let (st, lang) = snap_for_ipc
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| ("idle".into(), "en".into()));
            IpcResponse::ok(Some(st), Some(lang))
        });

        APP.with(|c| *c.borrow_mut() = Some(Rc::new(RefCell::new(app))));
        IPC_QUEUE.with(|q| *q.borrow_mut() = Some(queue));

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        ipc_handle.stop();
        hk.unregister_all();
    }
}
