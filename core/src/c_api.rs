use crate::core::Core;
use crate::engine::TranscribeOutcome;
use crate::store::{self, InstallCtx};
use serde_json::{json, Value};
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_float, c_int, c_void};
use std::path::PathBuf;
use std::sync::Mutex;

pub type TtProgressFn =
    Option<extern "C" fn(user: *mut c_void, pack_id: *const c_char, done: u64, total: u64)>;

pub struct TtCore {
    inner: Mutex<Core>,
}

fn to_c_string(value: &Value) -> *mut c_char {
    let s = value.to_string();
    match CString::new(s) {
        Ok(c) => c.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn err_json(message: impl Into<String>) -> *mut c_char {
    to_c_string(&json!({"ok": false, "error": message.into()}))
}

unsafe fn opt_c_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
}

fn lock_core<'a>(core: *mut TtCore) -> Option<std::sync::MutexGuard<'a, Core>> {
    if core.is_null() {
        return None;
    }
    let core = unsafe { &*core };
    Some(core.inner.lock().unwrap_or_else(|e| e.into_inner()))
}

#[no_mangle]
pub extern "C" fn tt_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn tt_init(data_dir_override: *const c_char) -> *mut TtCore {
    let dir = unsafe { opt_c_string(data_dir_override) }.map(PathBuf::from);
    match Core::open(dir, None) {
        Ok(core) => Box::into_raw(Box::new(TtCore { inner: Mutex::new(core) })),
        Err(e) => {
            eprintln!("[TinyTiro] core init failed: {e}");
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn tt_init_with_manifest(
    data_dir_override: *const c_char,
    manifest_path: *const c_char,
) -> *mut TtCore {
    let dir = unsafe { opt_c_string(data_dir_override) }.map(PathBuf::from);
    let manifest = unsafe { opt_c_string(manifest_path) }.map(PathBuf::from);
    match Core::open(dir, manifest) {
        Ok(core) => Box::into_raw(Box::new(TtCore { inner: Mutex::new(core) })),
        Err(e) => {
            eprintln!("[TinyTiro] core init failed: {e}");
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn tt_shutdown(core: *mut TtCore) {
    if !core.is_null() {
        unsafe {
            drop(Box::from_raw(core));
        }
    }
}

#[no_mangle]
pub extern "C" fn tt_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

#[no_mangle]
pub extern "C" fn tt_catalog_json(core: *mut TtCore) -> *mut c_char {
    match lock_core(core) {
        Some(c) => to_c_string(&c.catalog_json()),
        None => err_json("core is null"),
    }
}

#[no_mangle]
pub extern "C" fn tt_state_json(core: *mut TtCore) -> *mut c_char {
    match lock_core(core) {
        Some(c) => to_c_string(&c.state_json()),
        None => err_json("core is null"),
    }
}

#[no_mangle]
pub extern "C" fn tt_set_active(core: *mut TtCore, codes_json: *const c_char) -> *mut c_char {
    let Some(mut c) = lock_core(core) else {
        return err_json("core is null");
    };
    let raw = match unsafe { opt_c_string(codes_json) } {
        Some(s) => s,
        None => return err_json("codes_json is null"),
    };
    let codes: Vec<String> = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return err_json(format!("invalid codes JSON: {e}")),
    };
    match c.set_active(&codes) {
        Ok(()) => to_c_string(&json!({"ok": true, "state": c.state_json()})),
        Err(e) => err_json(e),
    }
}

#[no_mangle]
pub extern "C" fn tt_set_current(core: *mut TtCore, code: *const c_char) -> *mut c_char {
    let Some(mut c) = lock_core(core) else {
        return err_json("core is null");
    };
    let code = match unsafe { opt_c_string(code) } {
        Some(s) => s,
        None => return err_json("code is null"),
    };
    match c.set_current(&code) {
        Ok(current) => to_c_string(&json!({"ok": true, "current": current, "state": c.state_json()})),
        Err(e) => err_json(e),
    }
}

#[no_mangle]
pub extern "C" fn tt_cycle_next(core: *mut TtCore) -> *mut c_char {
    let Some(mut c) = lock_core(core) else {
        return err_json("core is null");
    };
    match c.cycle_next() {
        Ok(current) => to_c_string(&json!({"ok": true, "current": current, "state": c.state_json()})),
        Err(e) => err_json(e),
    }
}

#[no_mangle]
pub extern "C" fn tt_prepare_language(core: *mut TtCore, code: *const c_char) -> *mut c_char {
    let Some(mut c) = lock_core(core) else {
        return err_json("core is null");
    };
    let Some(code) = (unsafe { opt_c_string(code) }) else {
        return err_json("code is null");
    };
    match c.prepare_language(&code) {
        Ok(()) => to_c_string(&json!({"ok": true})),
        Err(e) => err_json(e),
    }
}

#[no_mangle]
pub extern "C" fn tt_update_config(core: *mut TtCore, patch_json: *const c_char) -> *mut c_char {
    let Some(mut c) = lock_core(core) else {
        return err_json("core is null");
    };
    let raw = match unsafe { opt_c_string(patch_json) } {
        Some(s) => s,
        None => return err_json("patch_json is null"),
    };
    let patch: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return err_json(format!("invalid config JSON: {e}")),
    };
    match c.update_config(&patch) {
        Ok(()) => to_c_string(&json!({"ok": true, "state": c.state_json()})),
        Err(e) => err_json(e),
    }
}

#[no_mangle]
pub extern "C" fn tt_pack_status(core: *mut TtCore, pack_id: *const c_char) -> *mut c_char {
    let Some(c) = lock_core(core) else {
        return err_json("core is null");
    };
    let Some(id) = (unsafe { opt_c_string(pack_id) }) else {
        return err_json("pack_id is null");
    };
    match c.catalog.manifest.pack(&id) {
        Some(p) => {
            let installed = c.pack_path(p).exists();
            to_c_string(&json!({
                "ok": true,
                "id": p.id,
                "status": c.pack_status(p),
                "installed": installed,
                "installed_bytes": if installed { std::fs::metadata(c.pack_path(p)).map(|m| m.len()).unwrap_or(0) } else { 0 },
            }))
        }
        None => err_json(format!("unknown pack '{id}'")),
    }
}

#[no_mangle]
pub extern "C" fn tt_transcribe(
    core: *mut TtCore,
    pcm: *const c_float,
    n: usize,
    lang: *const c_char,
) -> *mut c_char {
    let Some(mut c) = lock_core(core) else {
        return err_json("core is null");
    };
    let lang = match unsafe { opt_c_string(lang) } {
        Some(s) => s,
        None => return err_json("lang is null"),
    };
    let samples: Vec<f32> = if n == 0 || pcm.is_null() {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(pcm, n) }.to_vec()
    };
    match c.transcribe(&samples, &lang) {
        TranscribeOutcome::Success(text) => {
            let pack = c.catalog.pack_for(&lang).map(|p| p.id.clone());
            to_c_string(&json!({"status": "ok", "text": text, "pack": pack}))
        }
        TranscribeOutcome::NoSpeech => to_c_string(&json!({"status": "nospeech"})),
        TranscribeOutcome::Failure(e) => to_c_string(&json!({"status": "error", "error": e})),
    }
}

#[no_mangle]
pub extern "C" fn tt_calibrate(core: *mut TtCore, pcm: *const c_float, n: usize) -> *mut c_char {
    let Some(c) = lock_core(core) else {
        return err_json("core is null");
    };
    let samples: Vec<f32> = if n == 0 || pcm.is_null() {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(pcm, n) }.to_vec()
    };
    match c.calibrate(&samples) {
        Ok(res) => to_c_string(&json!({
            "ok": true,
            "candidates": res.candidates,
            "sure": res.sure,
            "speech_seconds": res.speech_seconds,
        })),
        Err(e) => err_json(e),
    }
}

#[no_mangle]
pub extern "C" fn tt_install_pack(
    core: *mut TtCore,
    pack_id: *const c_char,
    with_shared: c_int,
    progress: TtProgressFn,
    user: *mut c_void,
    cancel_flag: *const c_int,
) -> *mut c_char {
    if core.is_null() {
        return err_json("core is null");
    }
    let core_ref = unsafe { &*core };
    let Some(id) = (unsafe { opt_c_string(pack_id) }) else {
        return err_json("pack_id is null");
    };
    let c_id = match CString::new(id.clone()) {
        Ok(s) => s,
        Err(_) => return err_json("invalid pack_id"),
    };
    let cbid = c_id.as_ptr();
    let progress_closure: Option<Box<dyn Fn(u64, u64)>> = if progress.is_some() {
        Some(Box::new(move |done: u64, total: u64| {
            if let Some(f) = progress {
                f(user, cbid, done, total);
            }
        }))
    } else {
        None
    };
    let cancel_closure: Option<Box<dyn Fn() -> bool>> = if cancel_flag.is_null() {
        None
    } else {
        Some(Box::new(move || unsafe { std::ptr::read_volatile(cancel_flag) != 0 }))
    };

    // Take what we need under the lock, then release it for the whole network
    // transfer so the UI can keep reading live statuses and cancel.
    let (catalog, models_dir, pack, shared) = {
        let mut c = core_ref.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pack) = c.catalog.manifest.pack(&id).cloned() else {
            return err_json(format!("unknown pack '{id}'"));
        };
        if c.downloading.contains(&pack.id) {
            return err_json(format!("pack '{}' is already downloading", pack.id));
        }
        c.downloading.insert(pack.id.clone());
        (
            c.catalog.clone(),
            c.models_dir.clone(),
            pack,
            c.catalog.manifest.shared.clone(),
        )
    };

    let result = (|| -> Result<(), crate::store::InstallError> {
        if with_shared != 0 {
            for s in &shared {
                if models_dir.join(&s.file).exists() {
                    continue;
                }
                let ctx = InstallCtx {
                    base_url: &catalog.manifest.base_url,
                    models_dir: &models_dir,
                    catalog: &catalog,
                    progress: progress_closure.as_deref(),
                    cancel: cancel_closure.as_deref(),
                };
                store::install_shared(&ctx, s)?;
            }
        }
        let ctx = InstallCtx {
            base_url: &catalog.manifest.base_url,
            models_dir: &models_dir,
            catalog: &catalog,
            progress: progress_closure.as_deref(),
            cancel: cancel_closure.as_deref(),
        };
        store::install_pack(&ctx, &pack)
    })();

    let mut c = core_ref.inner.lock().unwrap_or_else(|e| e.into_inner());
    c.downloading.remove(&pack.id);
    match &result {
        Ok(()) => {
            c.corrupted.remove(&pack.id);
            to_c_string(&json!({
                "ok": true,
                "id": id,
                "status": c.pack_status(&pack),
            }))
        }
        Err(e) => {
            if !e.cancelled {
                crate::engine::Engine::log(&format!("install pack {} failed: {}", pack.id, e.message));
            }
            to_c_string(&json!({
                "ok": false,
                "error": e.message,
                "cancelled": e.cancelled,
            }))
        }
    }
}

#[no_mangle]
pub extern "C" fn tt_install_shared(
    core: *mut TtCore,
    shared_id: *const c_char,
    progress: TtProgressFn,
    user: *mut c_void,
    cancel_flag: *const c_int,
) -> *mut c_char {
    if core.is_null() {
        return err_json("core is null");
    }
    let core_ref = unsafe { &*core };
    let Some(id) = (unsafe { opt_c_string(shared_id) }) else {
        return err_json("shared_id is null");
    };
    let c_id = match CString::new(id.clone()) {
        Ok(s) => s,
        Err(_) => return err_json("invalid shared_id"),
    };
    let cbid = c_id.as_ptr();
    let progress_closure: Option<Box<dyn Fn(u64, u64)>> = if progress.is_some() {
        Some(Box::new(move |done: u64, total: u64| {
            if let Some(f) = progress {
                f(user, cbid, done, total);
            }
        }))
    } else {
        None
    };
    let cancel_closure: Option<Box<dyn Fn() -> bool>> = if cancel_flag.is_null() {
        None
    } else {
        Some(Box::new(move || unsafe { std::ptr::read_volatile(cancel_flag) != 0 }))
    };

    let (catalog, models_dir, shared) = {
        let mut c = core_ref.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(shared) = c.catalog.manifest.shared(&id).cloned() else {
            return err_json(format!("unknown shared file '{id}'"));
        };
        let key = format!("shared:{id}");
        if c.downloading.contains(&key) {
            return err_json(format!("shared file '{id}' is already downloading"));
        }
        c.downloading.insert(key);
        (c.catalog.clone(), c.models_dir.clone(), shared)
    };
    let ctx = InstallCtx {
        base_url: &catalog.manifest.base_url,
        models_dir: &models_dir,
        catalog: &catalog,
        progress: progress_closure.as_deref(),
        cancel: cancel_closure.as_deref(),
    };
    let result = store::install_shared(&ctx, &shared);
    let mut c = core_ref.inner.lock().unwrap_or_else(|e| e.into_inner());
    c.downloading.remove(&format!("shared:{id}"));
    match result {
        Ok(()) => to_c_string(&json!({"ok": true, "id": id})),
        Err(e) => {
            if !e.cancelled {
                crate::engine::Engine::log(&format!("install shared {} failed: {}", id, e.message));
            }
            to_c_string(&json!({"ok": false, "error": e.message, "cancelled": e.cancelled}))
        }
    }
}

#[no_mangle]
pub extern "C" fn tt_remove_pack(core: *mut TtCore, pack_id: *const c_char) -> *mut c_char {
    let Some(mut c) = lock_core(core) else {
        return err_json("core is null");
    };
    let Some(id) = (unsafe { opt_c_string(pack_id) }) else {
        return err_json("pack_id is null");
    };
    match c.remove_pack(&id) {
        Ok(removed) => to_c_string(&json!({"ok": true, "removed": removed, "id": id})),
        Err(e) => err_json(e),
    }
}
