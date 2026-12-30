//! Slint UI wiring for Linux: connects `apps/desktop/ui/app.slint`
//! (`LanguageManagerWindow` + `CalibrationSheet`) to `tinytiro-core`,
//! `tinytiro-desktop::manager`, and `LinuxAudioCapture`.

#![cfg(target_os = "linux")]

use crate::audio::LinuxAudioCapture;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tinytiro_core::store::{self, InstallCtx};
use tinytiro_core::Core;
use tinytiro_desktop::audio::meets_minimum_utterance;
use tinytiro_desktop::manager::{build_pack_rows, format_bytes, removal_frees_pack};

slint::include_modules!();

#[derive(Default)]
struct UiState {
    query: String,
    expanded_variants: HashSet<String>,
    download_progress: HashMap<String, f32>,
    download_errors: HashMap<String, String>,
    cancel_flags: HashMap<String, Arc<AtomicBool>>,
}

fn build_active_model(core: &Core) -> ModelRc<ActiveLangItem> {
    let total = core.config.active.len();
    let items: Vec<ActiveLangItem> = core
        .config
        .active
        .iter()
        .enumerate()
        .map(|(idx, code)| {
            let entry = core.catalog.language(code);
            let pack = core.catalog.pack_for(code);
            let pack_id = pack.map(|p| p.id.clone()).unwrap_or_default();
            let pack_installed = pack
                .map(|p| core.pack_status(p) == "installed")
                .unwrap_or(false);
            ActiveLangItem {
                code: code.clone().into(),
                name_en: entry
                    .map(|e| e.name_en.clone())
                    .unwrap_or_else(|| code.clone())
                    .into(),
                native_name: entry
                    .map(|e| e.native_name.clone())
                    .unwrap_or_else(|| code.clone())
                    .into(),
                pack_id: pack_id.into(),
                pack_installed,
                current: *code == core.config.current,
                frees_pack_on_remove: removal_frees_pack(&core.catalog, &core.config.active, code),
                can_move_up: idx > 0,
                can_move_down: idx + 1 < total,
            }
        })
        .collect();
    ModelRc::new(VecModel::from(items))
}

fn build_catalog_model(core: &Core, ui: &UiState) -> ModelRc<PackLangItem> {
    let groups =
        build_pack_rows(&core.catalog, &core.config.active, &core.config.current, &ui.query);
    let mut items = Vec::new();
    for g in groups {
        let pack = core.catalog.manifest.pack(&g.pack_id);
        let status = pack.map(|p| core.pack_status(p)).unwrap_or("missing");
        let downloading = ui.cancel_flags.contains_key(&g.pack_id) || status == "downloading";
        let progress = ui.download_progress.get(&g.pack_id).copied().unwrap_or(0.0);
        let error_message = ui
            .download_errors
            .get(&g.pack_id)
            .cloned()
            .unwrap_or_default();
        for row in g.primaries {
            let variants: Vec<VariantItem> = row
                .variants
                .iter()
                .map(|v| VariantItem {
                    code: v.code.clone().into(),
                    name_en: v.name_en.clone().into(),
                    native_name: v.native_name.clone().into(),
                    variant_label: v.variant_label.clone().unwrap_or_default().into(),
                    active: v.active,
                })
                .collect();
            let expanded = ui.expanded_variants.contains(&row.code);
            items.push(PackLangItem {
                pack_id: g.pack_id.clone().into(),
                code: row.code.into(),
                name_en: row.name_en.into(),
                native_name: row.native_name.into(),
                sibling_hint: row.sibling_hint.unwrap_or_default().into(),
                size_label: format_bytes(g.size_bytes).into(),
                installed: status == "installed",
                corrupted: status == "corrupted",
                downloading,
                progress,
                error_message: error_message.clone().into(),
                active: row.active,
                variant_count: variants.len() as i32,
                variants_expanded: expanded,
                variants: ModelRc::new(VecModel::from(variants)),
            });
        }
    }
    ModelRc::new(VecModel::from(items))
}

fn disk_usage_label(core: &Core) -> SharedString {
    let pack_bytes: u64 = core
        .catalog
        .manifest
        .packs
        .iter()
        .filter(|p| core.models_dir.join(&p.file).exists())
        .map(|p| {
            std::fs::metadata(core.models_dir.join(&p.file))
                .map(|m| m.len())
                .unwrap_or(0)
        })
        .sum();
    let shared_bytes: u64 = core
        .catalog
        .manifest
        .shared
        .iter()
        .filter(|s| core.models_dir.join(&s.file).exists())
        .map(|s| {
            std::fs::metadata(core.models_dir.join(&s.file))
                .map(|m| m.len())
                .unwrap_or(0)
        })
        .sum();
    format_bytes(pack_bytes + shared_bytes).into()
}

fn ready_for_dictation(core: &Core) -> bool {
    let shared_ok = core
        .catalog
        .manifest
        .shared
        .iter()
        .all(|s| s.id == "tinylid" || core.models_dir.join(&s.file).exists());
    let pack_ok = core
        .catalog
        .pack_for(&core.config.current)
        .map(|p| core.pack_status(p) == "installed")
        .unwrap_or(false);
    shared_ok && pack_ok
}

fn calibration_needs_model(core: &Core) -> bool {
    !core.models_dir.join("tinylid.bin").exists()
        || !core.models_dir.join("silero_vad.onnx").exists()
}

fn refresh(win: &LanguageManagerWindow, core: &Core, ui: &UiState) {
    win.set_active_languages(build_active_model(core));
    win.set_catalog_languages(build_catalog_model(core, ui));
    win.set_disk_usage(disk_usage_label(core));
    win.set_ready_for_dictation(ready_for_dictation(core));
    win.set_hotkey_toggle(core.config.hotkey_toggle.clone().into());
    win.set_hotkey_next(core.config.hotkey_next.clone().into());
}

fn start_pack_download(
    pack_id: String,
    core: &Rc<RefCell<Core>>,
    ui: &Rc<RefCell<UiState>>,
    weak: &slint::Weak<LanguageManagerWindow>,
) {
    if ui.borrow().cancel_flags.contains_key(&pack_id) {
        return;
    }
    let Some((catalog, models_dir, base_url, pack, shared_missing)) = ({
        let c = core.borrow();
        c.catalog.manifest.pack(&pack_id).cloned().map(|p| {
            let missing_shared = c
                .catalog
                .manifest
                .shared
                .iter()
                .filter(|s| s.id != "tinylid" && !c.models_dir.join(&s.file).exists())
                .cloned()
                .collect::<Vec<_>>();
            (
                c.catalog.clone(),
                c.models_dir.clone(),
                c.catalog.manifest.base_url.clone(),
                p,
                missing_shared,
            )
        })
    }) else {
        return;
    };

    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut st = ui.borrow_mut();
        st.download_errors.remove(&pack_id);
        st.download_progress.insert(pack_id.clone(), 0.0);
        st.cancel_flags.insert(pack_id.clone(), Arc::clone(&cancel));
    }
    if let Some(w) = weak.upgrade() {
        w.set_status_message(format!("Downloading pack {pack_id}…").into());
        refresh(&w, &core.borrow(), &ui.borrow());
    }

    let cancel_worker = Arc::clone(&cancel);
    let weak_bg = weak.clone();
    let pack_id_worker = pack_id.clone();

    std::thread::spawn(move || {
        let weak_prog = weak_bg.clone();
        let pid_prog = pack_id_worker.clone();
        let progress = |done: u64, total: u64| {
            let frac = if total > 0 {
                (done as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let _ = slint::invoke_from_event_loop({
                let weak_prog = weak_prog.clone();
                let pid_prog = pid_prog.clone();
                move || {
                    if let Some(w) = weak_prog.upgrade() {
                        w.set_status_message(
                            format!("Downloading {pid_prog}… {:.0}%", frac * 100.0).into(),
                        );
                    }
                }
            });
        };
        let cancel_cb = || cancel_worker.load(Ordering::Relaxed);
        let ctx = InstallCtx {
            base_url: &base_url,
            models_dir: &models_dir,
            catalog: &catalog,
            progress: Some(&progress),
            cancel: Some(&cancel_cb),
        };
        let mut result = Ok(());
        for s in &shared_missing {
            if let Err(e) = store::install_shared(&ctx, s) {
                result = Err(e);
                break;
            }
        }
        if result.is_ok() {
            result = store::install_pack(&ctx, &pack);
        }

        let msg = match result {
            Ok(()) => format!("Installed pack {pack_id_worker}"),
            Err(e) if e.cancelled => format!("Cancelled {pack_id_worker}"),
            Err(e) => format!("Download failed ({pack_id_worker}): {}", e.message),
        };
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(w) = weak_bg.upgrade() {
                w.set_status_message(msg.into());
            }
        });
    });
}

fn open_calibration_sheet(
    core: Rc<RefCell<Core>>,
    ui: Rc<RefCell<UiState>>,
    parent_weak: slint::Weak<LanguageManagerWindow>,
) {
    let Ok(sheet) = CalibrationSheet::new() else {
        return;
    };
    sheet.set_needs_model(calibration_needs_model(&core.borrow()));

    let manual_codes: Vec<String> = {
        let c = core.borrow();
        let mut list: Vec<_> = c
            .catalog
            .languages
            .iter()
            .filter(|l| l.primary)
            .map(|l| l.code.clone())
            .collect();
        list.sort();
        list
    };
    let manual_labels: Vec<SharedString> = {
        let c = core.borrow();
        manual_codes
            .iter()
            .map(|code| {
                c.catalog
                    .language(code)
                    .map(|l| format!("{} · {} [{}]", l.native_name, l.name_en, l.code).into())
                    .unwrap_or_else(|| code.clone().into())
            })
            .collect()
    };
    sheet.set_manual_languages(ModelRc::new(VecModel::from(manual_labels)));

    let capture: Rc<RefCell<Option<LinuxAudioCapture>>> = Rc::new(RefCell::new(None));

    {
        let core = Rc::clone(&core);
        let weak = sheet.as_weak();
        sheet.on_download_calibration_model(move || {
            let (catalog, models_dir, base_url, missing) = {
                let c = core.borrow();
                let missing = c
                    .catalog
                    .manifest
                    .shared
                    .iter()
                    .filter(|s| {
                        (s.id == "tinylid" || s.id == "silero-vad")
                            && !c.models_dir.join(&s.file).exists()
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                (
                    c.catalog.clone(),
                    c.models_dir.clone(),
                    c.catalog.manifest.base_url.clone(),
                    missing,
                )
            };
            let ctx = InstallCtx {
                base_url: &base_url,
                models_dir: &models_dir,
                catalog: &catalog,
                progress: None,
                cancel: None,
            };
            let mut err_msg = None;
            for s in &missing {
                if let Err(e) = store::install_shared(&ctx, s) {
                    err_msg = Some(e.message);
                    break;
                }
            }
            if let Some(sh) = weak.upgrade() {
                sh.set_needs_model(calibration_needs_model(&core.borrow()));
                sh.set_status_text(
                    err_msg
                        .unwrap_or_else(|| {
                            "Calibration model ready. Press Start Recording and speak naturally."
                                .into()
                        })
                        .into(),
                );
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let capture = Rc::clone(&capture);
        let weak = sheet.as_weak();
        sheet.on_toggle_recording(move || {
            let Some(sh) = weak.upgrade() else { return };
            let active_cap = capture.borrow_mut().take();
            if let Some(cap) = active_cap {
                sh.set_recording(false);
                sh.set_analyzing(true);
                sh.set_status_text("Analyzing speech…".into());
                let samples = cap.stop();
                if !meets_minimum_utterance(&samples) {
                    sh.set_analyzing(false);
                    sh.set_status_text("Too short or silent — speak for at least 3 seconds.".into());
                    return;
                }
                match core.borrow().calibrate(&samples) {
                    Ok(res) => {
                        let items: Vec<CalibrationCandidateItem> = res
                            .candidates
                            .into_iter()
                            .map(|c| CalibrationCandidateItem {
                                code: c.code.into(),
                                name_en: c.name_en.into(),
                                native_name: c.native_name.into(),
                                pack_id: c.pack.into(),
                                probability_pct: (c.p * 100.0).round() as i32,
                            })
                            .collect();
                        sh.set_sure(res.sure);
                        sh.set_candidates(ModelRc::new(VecModel::from(items)));
                        sh.set_elapsed_label(format!("{:.1} s", res.speech_seconds).into());
                        sh.set_status_text(
                            if res.sure {
                                "Select a language below and confirm to add it."
                            } else {
                                "Low confidence — confirm a candidate or pick manually."
                            }
                            .into(),
                        );
                    }
                    Err(e) => {
                        sh.set_status_text(format!("Detection failed: {e}").into());
                    }
                }
                sh.set_analyzing(false);
            } else {
                match LinuxAudioCapture::start_default() {
                    Ok(cap) => {
                        *capture.borrow_mut() = Some(cap);
                        sh.set_recording(true);
                        sh.set_status_text("Recording… speak naturally, then press Stop & Detect.".into());
                    }
                    Err(e) => {
                        sh.set_status_text(format!("Microphone error: {e}").into());
                    }
                }
            }
        });
    }

    {
        let weak = sheet.as_weak();
        sheet.on_select_candidate(move |code| {
            if let Some(sh) = weak.upgrade() {
                sh.set_selected_code(code);
            }
        });
    }

    {
        let weak = sheet.as_weak();
        let manual_codes = manual_codes.clone();
        sheet.on_manual_selected(move |idx| {
            if idx >= 0 {
                if let (Some(sh), Some(code)) = (weak.upgrade(), manual_codes.get(idx as usize)) {
                    sh.set_selected_code(code.clone().into());
                }
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = sheet.as_weak();
        let parent_weak = parent_weak.clone();
        sheet.on_confirm_add(move || {
            let Some(sh) = weak.upgrade() else { return };
            let code = sh.get_selected_code().to_string();
            if !code.is_empty() {
                let mut c = core.borrow_mut();
                let mut active = c.config.active.clone();
                if !active.iter().any(|a| a.eq_ignore_ascii_case(&code)) {
                    active.push(code.clone());
                    let _ = c.set_active(&active);
                }
                if let Some(p) = parent_weak.upgrade() {
                    refresh(&p, &c, &ui.borrow());
                }
            }
            let _ = sh.hide();
        });
    }

    {
        let capture = Rc::clone(&capture);
        let weak = sheet.as_weak();
        sheet.on_cancel(move || {
            if let Some(cap) = capture.borrow_mut().take() {
                let _ = cap.stop();
            }
            if let Some(sh) = weak.upgrade() {
                let _ = sh.hide();
            }
        });
    }

    let _ = sheet.show();
}

/// Opens the Slint Manage Languages / Onboarding window with full live callbacks.
pub fn open_language_manager_shared(
    core: Rc<RefCell<Core>>,
    onboarding: bool,
    wayland_mode: bool,
) -> Result<(), String> {
    let win = LanguageManagerWindow::new().map_err(|e| format!("Slint window init: {e}"))?;
    let ui = Rc::new(RefCell::new(UiState::default()));
    win.set_onboarding(onboarding);
    win.set_wayland_mode(wayland_mode);
    win.set_platform_hint(if wayland_mode {
        "Wayland mode: bind a desktop shortcut to `tinytiro toggle`. Transcripts are placed on the clipboard with a notification.".into()
    } else {
        "X11 mode: Ctrl+Alt+Space toggles dictation, Ctrl+Alt+Shift+Space cycles languages.".into()
    });
    refresh(&win, &core.borrow(), &ui.borrow());

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_search_changed(move |text| {
            ui.borrow_mut().query = text.to_string();
            if let Some(w) = weak.upgrade() {
                refresh(&w, &core.borrow(), &ui.borrow());
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_toggle_variants(move |code| {
            let mut st = ui.borrow_mut();
            let key = code.to_string();
            if !st.expanded_variants.remove(&key) {
                st.expanded_variants.insert(key);
            }
            drop(st);
            if let Some(w) = weak.upgrade() {
                refresh(&w, &core.borrow(), &ui.borrow());
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_set_current(move |code| {
            let _ = core.borrow_mut().set_current(code.as_str());
            if let Some(w) = weak.upgrade() {
                refresh(&w, &core.borrow(), &ui.borrow());
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_add_language(move |code| {
            let mut c = core.borrow_mut();
            let mut active = c.config.active.clone();
            let code_s = code.to_string();
            if !active.iter().any(|a| a.eq_ignore_ascii_case(&code_s)) {
                active.push(code_s);
                let _ = c.set_active(&active);
            }
            if let Some(w) = weak.upgrade() {
                refresh(&w, &c, &ui.borrow());
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_add_variant(move |code| {
            let mut c = core.borrow_mut();
            let mut active = c.config.active.clone();
            let code_s = code.to_string();
            if !active.iter().any(|a| a.eq_ignore_ascii_case(&code_s)) {
                active.push(code_s);
                let _ = c.set_active(&active);
            }
            if let Some(w) = weak.upgrade() {
                refresh(&w, &c, &ui.borrow());
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_remove_language(move |code| {
            let mut c = core.borrow_mut();
            let code_s = code.to_string();
            let frees = removal_frees_pack(&c.catalog, &c.config.active, &code_s);
            let pack_id = c.catalog.pack_for(&code_s).map(|p| p.id.clone());
            let mut active = c.config.active.clone();
            active.retain(|a| !a.eq_ignore_ascii_case(&code_s));
            if !active.is_empty() && c.set_active(&active).is_ok() && frees {
                if let Some(id) = pack_id {
                    let _ = c.remove_pack(&id);
                }
            }
            if let Some(w) = weak.upgrade() {
                refresh(&w, &c, &ui.borrow());
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_move_up(move |code| {
            let mut c = core.borrow_mut();
            let mut active = c.config.active.clone();
            if let Some(idx) = active.iter().position(|a| a == code.as_str()) {
                if idx > 0 {
                    active.swap(idx, idx - 1);
                    let _ = c.set_active(&active);
                }
            }
            if let Some(w) = weak.upgrade() {
                refresh(&w, &c, &ui.borrow());
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_move_down(move |code| {
            let mut c = core.borrow_mut();
            let mut active = c.config.active.clone();
            if let Some(idx) = active.iter().position(|a| a == code.as_str()) {
                if idx + 1 < active.len() {
                    active.swap(idx, idx + 1);
                    let _ = c.set_active(&active);
                }
            }
            if let Some(w) = weak.upgrade() {
                refresh(&w, &c, &ui.borrow());
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_download_pack(move |pack_id| {
            start_pack_download(pack_id.to_string(), &core, &ui, &weak);
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_cancel_download(move |pack_id| {
            if let Some(flag) = ui.borrow().cancel_flags.get(pack_id.as_str()) {
                flag.store(true, Ordering::Relaxed);
            }
            if let Some(w) = weak.upgrade() {
                w.set_status_message(format!("Cancelling {pack_id}…").into());
                refresh(&w, &core.borrow(), &ui.borrow());
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_retry_download(move |pack_id| {
            ui.borrow_mut().download_errors.remove(pack_id.as_str());
            start_pack_download(pack_id.to_string(), &core, &ui, &weak);
        });
    }

    {
        let core = Rc::clone(&core);
        let ui = Rc::clone(&ui);
        let weak = win.as_weak();
        win.on_open_calibration(move || {
            open_calibration_sheet(Rc::clone(&core), Rc::clone(&ui), weak.clone());
        });
    }

    {
        let weak = win.as_weak();
        win.on_finish_clicked(move || {
            if let Some(w) = weak.upgrade() {
                let _ = w.hide();
            }
        });
    }

    win.run().map_err(|e| format!("Slint event loop: {e}"))
}
