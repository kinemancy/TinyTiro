use std::io::Write;

macro_rules! outln {
    ($($arg:tt)*) => {{
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

macro_rules! eoutln {
    ($($arg:tt)*) => {{
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}
use std::path::PathBuf;
use std::process::ExitCode;
use tinytiro_core::engine::TranscribeOutcome;
use tinytiro_core::Core;
use tinytiro_desktop::ipc::{self, IpcCommand, IpcRequest};

const VERSION: &str = "0.1.0-dev";

fn usage() {
    outln!(
        "TinyTiro {VERSION} — local hotkey dictation CLI (over tinytiro-core)

Usage:
  tinytiro toggle | start | stop | next-language | quit [--socket PATH] [--json]
  tinytiro status [--ipc] [--socket PATH] [--json] [--data-dir DIR] [--model-dir DIR]
  tinytiro transcribe --raw FILE --lang CODE [--repeat N] [--hold SECS] [--newline]
                      [--data-dir DIR] [--model-dir DIR] [--manifest FILE]
  tinytiro calibrate --raw FILE [--data-dir DIR] [--model-dir DIR]
  tinytiro packs [--json]
  tinytiro model list
  tinytiro model install ID [--with-shared] [--data-dir DIR] [--model-dir DIR]
  tinytiro model remove ID [--data-dir DIR] [--model-dir DIR]
  tinytiro language active [--json]
  tinytiro language set-current CODE
  tinytiro language next
  tinytiro language set-active CODES...   (comma- or space-separated codes)
  tinytiro --version
  tinytiro --help

Raw FILE is 16 kHz mono float32 little-endian samples. The transcript is
written to stdout with no added trailing newline unless --newline is given.
Diagnostics go to stderr; TINYTIRO_DEBUG=1 logs timings/counts, never text."
    );
}

struct Args {
    cmd: Vec<String>,
    flags: std::collections::HashMap<String, String>,
    switches: std::collections::HashSet<String>,
}

fn parse_args(raw: Vec<String>) -> Result<Args, String> {
    let mut cmd = Vec::new();
    let mut flags = std::collections::HashMap::new();
    let mut switches = std::collections::HashSet::new();
    let value_flags = [
        "--raw", "--lang", "--repeat", "--hold", "--data-dir", "--model-dir", "--manifest",
        "--socket",
    ];
    let bool_flags = ["--newline", "--with-shared", "--json", "--ipc"];
    let mut i = 0;
    while i < raw.len() {
        let a = &raw[i];
        if value_flags.contains(&a.as_str()) {
            if i + 1 >= raw.len() {
                return Err(format!("{a} needs a value"));
            }
            flags.insert(a.clone(), raw[i + 1].clone());
            i += 2;
        } else if bool_flags.contains(&a.as_str()) {
            switches.insert(a.clone());
            i += 1;
        } else if a.starts_with('-') {
            return Err(format!("unknown option {a}"));
        } else {
            cmd.push(a.clone());
            i += 1;
        }
    }
    Ok(Args { cmd, flags, switches })
}

fn open_core(args: &Args) -> Result<Core, String> {
    if let Some(model_dir) = args.flags.get("--model-dir") {
        std::env::set_var("TINYTIRO_MODEL_DIR", model_dir);
    }
    let data_dir = args.flags.get("--data-dir").map(PathBuf::from);
    let manifest = args.flags.get("--manifest").map(PathBuf::from);
    Core::open(data_dir, manifest)
}

fn read_raw(path: &str) -> Result<Vec<f32>, String> {
    let data = std::fs::read(path).map_err(|e| format!("could not read {path}: {e}"))?;
    if data.is_empty() || data.len() % 4 != 0 {
        return Err(format!(
            "{path} is empty or not a multiple of 4 bytes (float32 samples)"
        ));
    }
    let mut samples = Vec::with_capacity(data.len() / 4);
    for chunk in data.chunks_exact(4) {
        samples.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(samples)
}

fn cmd_transcribe(args: &Args) -> Result<(), String> {
    let raw = args.flags.get("--raw").ok_or("--raw FILE is required")?;
    let lang = args.flags.get("--lang").ok_or("--lang CODE is required")?;
    if lang.contains(',') {
        return Err("tinyasr accepts exactly one language code, not a list".into());
    }
    let repeat: usize = match args.flags.get("--repeat") {
        Some(v) => v.parse().map_err(|_| "--repeat needs a positive integer")?,
        None => 1,
    };
    if repeat == 0 {
        return Err("--repeat needs a positive integer".into());
    }
    let hold: f64 = match args.flags.get("--hold") {
        Some(v) => v.parse().map_err(|_| "--hold needs a non-negative number")?,
        None => 0.0,
    };
    let samples = read_raw(raw)?;
    let mut core = open_core(args)?;
    let mut final_text = String::new();
    for iteration in 1..=repeat {
        match core.transcribe(&samples, lang) {
            TranscribeOutcome::Success(text) => {
                if tinytiro_core::engine::Engine::debug_enabled() {
                    eoutln!(
                        "tinytiro: iteration {iteration} success chars={}",
                        text.chars().count()
                    );
                }
                final_text = text;
            }
            TranscribeOutcome::NoSpeech => {
                if tinytiro_core::engine::Engine::debug_enabled() {
                    eoutln!("tinytiro: iteration {iteration} noSpeech");
                }
                final_text.clear();
            }
            TranscribeOutcome::Failure(msg) => {
                return Err(msg);
            }
        }
    }
    if hold > 0.0 {
        std::thread::sleep(std::time::Duration::from_secs_f64(hold));
    }
    if !final_text.is_empty() {
        let stdout = std::io::stdout();
        let mut lock = stdout.lock();
        lock.write_all(final_text.as_bytes()).map_err(|e| e.to_string())?;
        if args.switches.contains("--newline") {
            lock.write_all(b"\n").map_err(|e| e.to_string())?;
        }
        lock.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn cmd_calibrate(args: &Args) -> Result<(), String> {
    let raw = args.flags.get("--raw").ok_or("--raw FILE is required")?;
    let samples = read_raw(raw)?;
    let core = open_core(args)?;
    match core.calibrate(&samples) {
        Ok(res) => {
            outln!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "sure": res.sure,
                    "speech_seconds": res.speech_seconds,
                    "candidates": res.candidates,
                }))
                .unwrap()
            );
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn cmd_ipc(args: &Args, command: IpcCommand) -> Result<(), String> {
    if let Some(sock) = args.flags.get("--socket") {
        std::env::set_var("TINYTIRO_SOCKET", sock);
    }
    let resp = ipc::send_default_command(&IpcRequest { command })?;
    if args.switches.contains("--json") {
        outln!("{}", serde_json::to_string_pretty(&resp).unwrap());
    } else if resp.ok {
        match (resp.state.as_deref(), resp.current_language.as_deref()) {
            (Some(st), Some(lang)) => outln!("{st} ({lang})"),
            (Some(st), None) => outln!("{st}"),
            _ => outln!("ok"),
        }
    } else {
        return Err(resp
            .message
            .unwrap_or_else(|| "IPC command failed".to_string()));
    }
    if resp.ok {
        Ok(())
    } else {
        Err(resp.message.unwrap_or_else(|| "IPC command failed".into()))
    }
}

fn cmd_status(args: &Args) -> Result<(), String> {
    if args.switches.contains("--ipc") {
        return cmd_ipc(args, IpcCommand::Status);
    }
    let core = open_core(args)?;
    if args.switches.contains("--json") {
        let combined = serde_json::json!({
            "state": core.state_json(),
            "catalog": core.catalog_json(),
        });
        outln!("{}", serde_json::to_string_pretty(&combined).unwrap());
    } else {
        outln!("TinyTiro {} (core {})", VERSION, env!("CARGO_PKG_VERSION"));
        outln!("data dir:   {}", core.data_dir.display());
        outln!("models dir: {}", core.models_dir.display());
        outln!("current:    {}", core.config.current);
        let active: Vec<String> = core.config.active.clone();
        outln!("active:     {}", active.join(", "));
        for p in &core.catalog.manifest.packs {
            let status = core.pack_status(p);
            let marker = if core.config.active.iter().any(|c| {
                core.catalog.pack_for(c).map(|pp| pp.id == p.id).unwrap_or(false)
            }) {
                "*"
            } else {
                " "
            };
            outln!("  {} {:18} {:10} {}", marker, p.id, status, p.languages.join(","));
        }
        for s in &core.catalog.manifest.shared {
            outln!("  shared {:12} {}", s.id, core.shared_status(&s.file));
        }
    }
    Ok(())
}

fn cmd_packs(args: &Args) -> Result<(), String> {
    let core = open_core(args)?;
    if args.switches.contains("--json") {
        outln!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "packs": core.catalog.manifest.packs.iter().map(|p| serde_json::json!({
                    "id": p.id, "status": core.pack_status(p), "languages": p.languages,
                    "size_bytes": p.size_bytes, "archive_bytes": p.archive_bytes,
                })).collect::<Vec<_>>(),
            }))
            .unwrap()
        );
    } else {
        for p in &core.catalog.manifest.packs {
            outln!("{:18} {:10} {}", p.id, core.pack_status(p), p.languages.join(","));
        }
    }
    Ok(())
}

fn cmd_model(args: &Args) -> Result<(), String> {
    let sub = args.cmd.get(1).map(String::as_str).unwrap_or("");
    match sub {
        "list" => cmd_packs(args),
        "install" => {
            let id = args.cmd.get(2).ok_or("model install needs a pack ID")?;
            let mut core = open_core(args)?;
            let with_shared = args.switches.contains("--with-shared");
            let result = core.install_pack(
                id,
                with_shared,
                Some(&|done, total| {
                    if total > 0 {
                        eoutln!("install {done}/{total} bytes");
                    }
                }),
                None,
            );
            match result {
                Ok(()) => {
                    outln!("installed {id}");
                    Ok(())
                }
                Err(e) => Err(e.message),
            }
        }
        "remove" => {
            let id = args.cmd.get(2).ok_or("model remove needs a pack ID")?;
            let mut core = open_core(args)?;
            match core.remove_pack(id) {
                Ok(removed) => {
                    outln!("{} {id}", if removed { "removed" } else { "not installed:" });
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
        _ => Err("usage: tinytiro model list|install ID|remove ID".into()),
    }
}

fn cmd_language(args: &Args) -> Result<(), String> {
    let sub = args.cmd.get(1).map(String::as_str).unwrap_or("");
    let mut core = open_core(args)?;
    match sub {
        "active" => {
            if args.switches.contains("--json") {
                outln!("{}", serde_json::to_string_pretty(&core.state_json()).unwrap());
            } else {
                for c in &core.config.active {
                    let mark = if c == &core.config.current { "*" } else { " " };
                    if let Some(l) = core.catalog.language(c) {
                        outln!("{mark} {} {} / {}", l.code, l.name_en, l.native_name);
                    }
                }
            }
            Ok(())
        }
        "set-current" => {
            let code = args.cmd.get(2).ok_or("language set-current needs a code")?;
            let current = core.set_current(code)?;
            outln!("{current}");
            Ok(())
        }
        "next" => {
            let current = core.cycle_next()?;
            outln!("{current}");
            Ok(())
        }
        "set-active" => {
            let mut codes: Vec<String> = Vec::new();
            for arg in args.cmd.iter().skip(2) {
                for part in arg.split(',') {
                    if !part.trim().is_empty() {
                        codes.push(part.trim().to_string());
                    }
                }
            }
            if codes.is_empty() {
                return Err("language set-active needs at least one code".into());
            }
            core.set_active(&codes)?;
            outln!("{}", core.config.active.join(","));
            Ok(())
        }
        _ => Err("usage: tinytiro language active|set-current CODE|next|set-active CODES...".into()),
    }
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() {
        usage();
        return ExitCode::from(2);
    }
    if raw.iter().any(|a| a == "--help" || a == "-h") {
        usage();
        return ExitCode::SUCCESS;
    }
    if raw.iter().any(|a| a == "--version" || a == "-V") {
        outln!("TinyTiro {VERSION} (core {})", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let args = match parse_args(raw) {
        Ok(a) => a,
        Err(e) => {
            eoutln!("tinytiro: {e}");
            return ExitCode::from(2);
        }
    };
    if args.switches.contains("--help") || args.cmd.first().map(|s| s.as_str()) == Some("help") {
        usage();
        return ExitCode::SUCCESS;
    }
    if args.cmd.first().map(|s| s.as_str()) == Some("--version")
        || args.cmd.first().map(|s| s.as_str()) == Some("version")
    {
        outln!("TinyTiro {VERSION} (core {})", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let result = match args.cmd.first().map(String::as_str) {
        Some("toggle") => cmd_ipc(&args, IpcCommand::Toggle),
        Some("start") => cmd_ipc(&args, IpcCommand::Start),
        Some("stop") => cmd_ipc(&args, IpcCommand::Stop),
        Some("next-language") => cmd_ipc(&args, IpcCommand::NextLanguage),
        Some("quit") => cmd_ipc(&args, IpcCommand::Quit),
        Some("transcribe") => cmd_transcribe(&args),
        Some("calibrate") => cmd_calibrate(&args),
        Some("status") => cmd_status(&args),
        Some("packs") => cmd_packs(&args),
        Some("model") => cmd_model(&args),
        Some("language") => cmd_language(&args),
        Some(other) => Err(format!("unknown command '{other}' (try --help)")),
        None => Err("missing command (try --help)".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eoutln!("tinytiro: {e}");
            ExitCode::from(1)
        }
    }
}
