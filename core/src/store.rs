use crate::catalog::{Catalog, Manifest, Pack, SharedFile};
use crate::ffi;
use sha2::{Digest, Sha256};
use std::ffi::CString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ERR_CANCELLED: &str = "cancelled";

#[derive(Debug, Clone)]
pub struct InstallError {
    pub message: String,
    pub cancelled: bool,
}

impl InstallError {
    pub fn new(message: impl Into<String>) -> Self {
        InstallError { message: message.into(), cancelled: false }
    }
    pub fn cancelled() -> Self {
        InstallError { message: ERR_CANCELLED.into(), cancelled: true }
    }
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for InstallError {}

pub type ProgressCb<'a> = Option<&'a dyn Fn(u64, u64)>;
pub type CancelCb<'a> = Option<&'a dyn Fn() -> bool>;

pub struct InstallCtx<'a> {
    pub base_url: &'a str,
    pub models_dir: &'a Path,
    pub catalog: &'a Catalog,
    pub progress: ProgressCb<'a>,
    pub cancel: CancelCb<'a>,
}

impl<'a> InstallCtx<'a> {
    fn is_cancelled(&self) -> bool {
        self.cancel.map(|f| f()).unwrap_or(false)
    }
    fn report(&self, done: u64, total: u64) {
        if let Some(cb) = self.progress {
            cb(done, total);
        }
    }
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn file_url_path(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    // file:///abs/path -> /abs/path; file://localhost/abs -> /abs
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let mut out = Vec::with_capacity(rest.len());
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hexval(bytes[i + 1]), hexval(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok().map(PathBuf::from)
}

fn hexval(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn disk_free_bytes(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let cpath = CString::new(path.as_os_str().as_bytes()).ok()?;
        unsafe {
            let mut st: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(cpath.as_ptr(), &mut st) == 0 {
                return Some((st.f_bavail as u64).saturating_mul(st.f_frsize as u64));
            }
        }
        None
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

fn progress_throttled(ctx: &InstallCtx, done: u64, total: u64, last: &mut Instant, last_done: &mut u64, force: bool) {
    if force || done.saturating_sub(*last_done) >= 262_144 || last.elapsed() >= Duration::from_millis(150) {
        ctx.report(done, total);
        *last = Instant::now();
        *last_done = done;
    }
}

/// Downloads `archive` from base_url to `.file.partial` with retries, progress
/// throttling and cancellation. Supports http(s) via ureq/rustls and file://
/// for offline tests/fixtures.
fn download_archive(
    ctx: &InstallCtx,
    archive: &str,
    expected_bytes: u64,
    file_name: &str,
) -> Result<PathBuf, InstallError> {
    if ctx.is_cancelled() {
        return Err(InstallError::cancelled());
    }
    fs::create_dir_all(ctx.models_dir)
        .map_err(|e| InstallError::new(format!("create models dir: {e}")))?;
    let partial = ctx.models_dir.join(format!(".{file_name}.partial"));
    let url = format!("{}/{}", ctx.base_url.trim_end_matches('/'), archive);

    if let Some(path) = file_url_path(&url) {
        let mut src = File::open(&path).map_err(|e| {
            InstallError::new(format!("open local source {}: {e}", path.display()))
        })?;
        let total = src.metadata().map(|m| m.len()).unwrap_or(expected_bytes);
        let mut dst = File::create(&partial)
            .map_err(|e| InstallError::new(format!("create {}: {e}", partial.display())))?;
        let mut buf = vec![0u8; 65536];
        let mut done = 0u64;
        let mut last = Instant::now();
        let mut last_done = 0u64;
        ctx.report(0, total);
        loop {
            if ctx.is_cancelled() {
                drop(dst);
                let _ = fs::remove_file(&partial);
                return Err(InstallError::cancelled());
            }
            let n = src.read(&mut buf).map_err(|e| InstallError::new(format!("read source: {e}")))?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n])
                .map_err(|e| InstallError::new(format!("write partial: {e}")))?;
            done += n as u64;
            progress_throttled(ctx, done, total, &mut last, &mut last_done, false);
        }
        dst.sync_all().map_err(|e| InstallError::new(format!("sync partial: {e}")))?;
        ctx.report(done, total);
        return Ok(partial);
    }

    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(InstallError::new(format!("unsupported model URL scheme: {url}")));
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .build();
    let mut last_err = String::new();
    for attempt in 1..=3 {
        if ctx.is_cancelled() {
            let _ = fs::remove_file(&partial);
            return Err(InstallError::cancelled());
        }
        match agent.get(&url).call() {
            Ok(resp) => {
                let total = resp
                    .header("Content-Length")
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(expected_bytes);
                let mut reader = resp.into_reader();
                let mut dst = match File::create(&partial) {
                    Ok(f) => f,
                    Err(e) => return Err(InstallError::new(format!("create {}: {e}", partial.display()))),
                };
                let mut buf = vec![0u8; 65536];
                let mut done = 0u64;
                let mut last = Instant::now();
                let mut last_done = 0u64;
                ctx.report(0, total);
                let mut failed = false;
                loop {
                    if ctx.is_cancelled() {
                        drop(dst);
                        let _ = fs::remove_file(&partial);
                        return Err(InstallError::cancelled());
                    }
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if let Err(e) = dst.write_all(&buf[..n]) {
                                last_err = format!("write partial: {e}");
                                failed = true;
                                break;
                            }
                            done += n as u64;
                            progress_throttled(ctx, done, total, &mut last, &mut last_done, false);
                        }
                        Err(e) => {
                            last_err = format!("download read error: {e}");
                            failed = true;
                            break;
                        }
                    }
                }
                if !failed {
                    if let Err(e) = dst.sync_all() {
                        last_err = format!("sync partial: {e}");
                    } else {
                        ctx.report(done, total);
                        return Ok(partial);
                    }
                }
                let _ = fs::remove_file(&partial);
            }
            Err(e) => {
                last_err = format!("download {url} failed: {e}");
                let _ = fs::remove_file(&partial);
            }
        }
        if attempt < 3 {
            std::thread::sleep(Duration::from_millis(250 * attempt as u64));
        }
    }
    Err(InstallError::new(last_err))
}

fn probe_pack_file(catalog: &Catalog, pack: &Pack, path: &Path, vad_path: &Path) -> Result<(), String> {
    let c_model = CString::new(path.to_string_lossy().as_bytes()).map_err(|_| "invalid model path".to_string())?;
    let c_vad = CString::new(vad_path.to_string_lossy().as_bytes()).map_err(|_| "invalid vad path".to_string())?;
    let mut err = [0i8; 512];
    let models = unsafe {
        ffi::tinyasr_load_file(c_model.as_ptr(), c_vad.as_ptr(), err.as_mut_ptr(), err.len())
    };
    if models.is_null() {
        let msg = unsafe { ffi::cstr_to_string(err.as_ptr()) };
        return Err(format!("tinyasr_load_file failed: {msg}"));
    }
    let count = unsafe { ffi::tinyasr_lang_count(models) };
    let mut found = Vec::new();
    for i in 0..count {
        let p = unsafe { ffi::tinyasr_lang(models, i) };
        if !p.is_null() {
            found.push(unsafe { ffi::cstr_to_string(p) });
        }
    }
    unsafe { ffi::tinyasr_free(models) };
    let missing: Vec<&String> = pack
        .languages
        .iter()
        .filter(|want| !found.iter().any(|c| c.eq_ignore_ascii_case(want)))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "pack {} lacks manifest language(s): {:?}",
            pack.id, missing
        ));
    }
    if let Some(l) = catalog.manifest.packs.iter().find(|p| p.id == pack.id) {
        if l.languages != pack.languages {
            return Err(format!("manifest/pack mismatch for {}", pack.id));
        }
    }
    Ok(())
}

fn verify_and_unpack(
    ctx: &InstallCtx,
    archive_path: &Path,
    expected_sha: &str,
    file_name: &str,
    unpacked_size: u64,
) -> Result<PathBuf, InstallError> {
    let actual = sha256_file(archive_path).map_err(InstallError::new)?;
    if !actual.eq_ignore_ascii_case(expected_sha) {
        let _ = fs::remove_file(archive_path);
        return Err(InstallError::new(format!(
            "SHA-256 mismatch for {file_name}: expected {expected_sha}, got {actual}"
        )));
    }
    let tmp = ctx.models_dir.join(format!(".{file_name}.unpack.tmp"));
    {
        let src = File::open(archive_path).map_err(|e| InstallError::new(format!("open archive: {e}")))?;
        let mut decoder = flate2::read::GzDecoder::new(src);
        let mut dst = File::create(&tmp)
            .map_err(|e| InstallError::new(format!("create {}: {e}", tmp.display())))?;
        let mut buf = [0u8; 65536];
        loop {
            if ctx.is_cancelled() {
                drop(dst);
                let _ = fs::remove_file(&tmp);
                let _ = fs::remove_file(archive_path);
                return Err(InstallError::cancelled());
            }
            let n = decoder
                .read(&mut buf)
                .map_err(|e| InstallError::new(format!("gzip decompress {file_name}: {e}")))?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n])
                .map_err(|e| InstallError::new(format!("write unpacked: {e}")))?;
        }
        dst.sync_all().map_err(|e| InstallError::new(format!("sync unpacked: {e}")))?;
    }
    if unpacked_size > 0 {
        let got = fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        if got != unpacked_size {
            let _ = fs::remove_file(&tmp);
            let _ = fs::remove_file(archive_path);
            return Err(InstallError::new(format!(
                "unpacked size mismatch for {file_name}: expected {unpacked_size}, got {got}"
            )));
        }
    }
    Ok(tmp)
}

fn finish_install(tmp: &Path, target: &Path) -> Result<(), InstallError> {
    #[cfg(windows)]
    if target.exists() {
        let _ = fs::remove_file(target);
    }
    fs::rename(tmp, target).map_err(|e| {
        let _ = fs::remove_file(tmp);
        InstallError::new(format!("rename {} -> {}: {e}", tmp.display(), target.display()))
    })
}

pub fn shared_path(models_dir: &Path, shared: &SharedFile) -> PathBuf {
    models_dir.join(&shared.file)
}
pub fn pack_path(models_dir: &Path, pack: &Pack) -> PathBuf {
    models_dir.join(&pack.file)
}

pub fn install_shared(ctx: &InstallCtx, shared: &SharedFile) -> Result<(), InstallError> {
    let target = shared_path(ctx.models_dir, shared);
    if target.exists() {
        return Ok(());
    }
    if ctx.is_cancelled() {
        return Err(InstallError::cancelled());
    }
    let needed = ((shared.size_bytes as f64) * 1.2) as u64;
    if let Some(free) = disk_free_bytes(ctx.models_dir) {
        if free < needed {
            return Err(InstallError::new(format!(
                "not enough disk space for {}: need about {} MiB, {} MiB free",
                shared.file,
                needed / (1024 * 1024),
                free / (1024 * 1024)
            )));
        }
    }
    let partial = download_archive(ctx, &shared.archive, shared.archive_bytes, &shared.file)?;
    if ctx.is_cancelled() {
        let _ = fs::remove_file(&partial);
        return Err(InstallError::cancelled());
    }
    let tmp = verify_and_unpack(ctx, &partial, &shared.archive_sha256, &shared.file, shared.size_bytes)?;
    let _ = fs::remove_file(&partial);
    if shared.id == "tinylid" {
        let bytes = fs::read(&tmp).map_err(|e| InstallError::new(format!("read tinylid: {e}")))?;
        let model = unsafe { ffi::tinylid_load(bytes.as_ptr(), bytes.len()) };
        if model.is_null() {
            let _ = fs::remove_file(&tmp);
            return Err(InstallError::new("downloaded tinylid.bin failed to load"));
        }
        unsafe { ffi::tinylid_free(model) };
    }
    finish_install(&tmp, &target)
}

pub fn install_pack(ctx: &InstallCtx, pack: &Pack) -> Result<(), InstallError> {
    let target = pack_path(ctx.models_dir, pack);
    if target.exists() {
        return Ok(());
    }
    if ctx.is_cancelled() {
        return Err(InstallError::cancelled());
    }
    let vad = ctx.models_dir.join("silero_vad.onnx");
    if !vad.exists() {
        return Err(InstallError::new("silero_vad.onnx is missing — install shared files first"));
    }
    let needed = ((pack.size_bytes as f64) * 1.2) as u64;
    if let Some(free) = disk_free_bytes(ctx.models_dir) {
        if free < needed {
            return Err(InstallError::new(format!(
                "not enough disk space for {}: need about {} MiB, {} MiB free",
                pack.file,
                needed / (1024 * 1024),
                free / (1024 * 1024)
            )));
        }
    }
    let partial = download_archive(ctx, &pack.archive, pack.archive_bytes, &pack.file)?;
    if ctx.is_cancelled() {
        let _ = fs::remove_file(&partial);
        return Err(InstallError::cancelled());
    }
    let tmp = verify_and_unpack(ctx, &partial, &pack.archive_sha256, &pack.file, pack.size_bytes)?;
    let _ = fs::remove_file(&partial);
    if let Err(e) = probe_pack_file(ctx.catalog, pack, &tmp, &vad) {
        let _ = fs::remove_file(&tmp);
        return Err(InstallError::new(format!(
            "language pack failed verification / corrupt: {e}"
        )));
    }
    finish_install(&tmp, &target)
}

pub fn remove_pack_file(models_dir: &Path, pack: &Pack) -> Result<bool, String> {
    let target = pack_path(models_dir, pack);
    if target.exists() {
        fs::remove_file(&target).map_err(|e| format!("remove {}: {e}", target.display()))?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Copies/hardlinks existing files from the legacy tinyasr model cache into the
/// new store. Packs are verified with tinyasr load + language probe.
pub fn migrate_from_old_models(
    models_dir: &Path,
    catalog: &Catalog,
    old_dir: &Path,
) -> Result<Vec<String>, String> {
    let mut migrated = Vec::new();
    if !old_dir.exists() || old_dir == models_dir {
        return Ok(migrated);
    }
    fs::create_dir_all(models_dir).map_err(|e| format!("create models dir: {e}"))?;
    for s in &catalog.manifest.shared {
        let dst = shared_path(models_dir, s);
        let src = old_dir.join(&s.file);
        if !dst.exists() && src.exists() {
            reuse_file(&src, &dst)?;
            migrated.push(s.file.clone());
        }
    }
    let vad = models_dir.join("silero_vad.onnx");
    for p in &catalog.manifest.packs {
        let dst = pack_path(models_dir, p);
        let src = old_dir.join(&p.file);
        if dst.exists() || !src.exists() {
            continue;
        }
        let tmp = models_dir.join(format!(".{}.migrate.tmp", p.file));
        let _ = fs::remove_file(&tmp);
        reuse_file(&src, &tmp)?;
        if vad.exists() {
            if let Err(e) = probe_pack_file(catalog, p, &tmp, &vad) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("migration verification failed for {}: {e}", p.file));
            }
        }
        finish_install(&tmp, &dst).map_err(|e| e.message)?;
        migrated.push(p.file.clone());
    }
    Ok(migrated)
}

fn reuse_file(src: &Path, dst: &Path) -> Result<(), String> {
    match fs::hard_link(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(src, dst).map_err(|e| format!("copy {} -> {}: {e}", src.display(), dst.display()))?;
            Ok(())
        }
    }
}

/// Validate downloaded/installed manifest data: ensure pack contains languages.
pub fn manifest_validate(manifest: &Manifest, catalog: &Catalog) -> Result<(), String> {
    let mut errors = Vec::new();
    for p in &manifest.packs {
        for l in &p.languages {
            if catalog.language(l).is_none() {
                errors.push(format!("manifest language {} not curated", l));
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}
