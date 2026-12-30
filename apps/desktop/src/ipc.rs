//! Single-instance IPC JSON-line protocol and transport helpers shared by
//! `tinytiro` CLI, Windows named pipe (`\\.\pipe\tinytiro`), and Linux/macOS
//! Unix domain socket (`$XDG_RUNTIME_DIR/tinytiro.sock`, override via `TINYTIRO_SOCKET`).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IpcCommand {
    Toggle,
    Start,
    Stop,
    NextLanguage,
    Status,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcRequest {
    pub command: IpcCommand,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl IpcRequest {
    pub fn to_line(&self) -> String {
        let mut s = serde_json::to_string(self).expect("serialize IpcRequest");
        s.push('\n');
        s
    }

    pub fn from_line(line: &str) -> Result<Self, String> {
        let trimmed = line.trim();
        if let Ok(req) = serde_json::from_str::<IpcRequest>(trimmed) {
            return Ok(req);
        }
        // Accept bare command tokens for convenient shell scripts.
        let cmd = match trimmed {
            "toggle" => IpcCommand::Toggle,
            "start" => IpcCommand::Start,
            "stop" => IpcCommand::Stop,
            "next-language" | "next" => IpcCommand::NextLanguage,
            "status" => IpcCommand::Status,
            "quit" => IpcCommand::Quit,
            _ => return Err(format!("unknown IPC command '{trimmed}'")),
        };
        Ok(IpcRequest { command: cmd })
    }
}

impl IpcResponse {
    pub fn ok(state: Option<String>, current_language: Option<String>) -> Self {
        IpcResponse {
            ok: true,
            state,
            current_language,
            message: None,
        }
    }

    pub fn err(message: impl Into<String>) -> Self {
        IpcResponse {
            ok: false,
            state: None,
            current_language: None,
            message: Some(message.into()),
        }
    }

    pub fn to_line(&self) -> String {
        let mut s = serde_json::to_string(self).expect("serialize IpcResponse");
        s.push('\n');
        s
    }
}

/// Platform endpoint identifier: Unix socket path on Unix, named pipe name on Windows.
/// Honors `TINYTIRO_SOCKET` when set (useful for tests and isolated instances).
pub fn unix_socket_path() -> PathBuf {
    if let Ok(override_path) = std::env::var("TINYTIRO_SOCKET") {
        if !override_path.is_empty() {
            return PathBuf::from(override_path);
        }
    }
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        if !runtime.is_empty() {
            return PathBuf::from(runtime).join("tinytiro.sock");
        }
    }
    std::env::temp_dir().join("tinytiro.sock")
}

pub fn windows_pipe_name() -> String {
    if let Ok(override_name) = std::env::var("TINYTIRO_SOCKET") {
        if !override_name.is_empty() {
            return override_name;
        }
    }
    r"\\.\pipe\tinytiro".to_string()
}

/// Sends an IPC command to the running TinyTiro instance using the default OS endpoint.
pub fn send_default_command(req: &IpcRequest) -> Result<IpcResponse, String> {
    #[cfg(unix)]
    {
        unix::send_command(&unix_socket_path(), req)
    }
    #[cfg(windows)]
    {
        windows_client::send_command(&windows_pipe_name(), req)
    }
}

#[cfg(unix)]
pub mod unix {
    use super::{IpcCommand, IpcRequest, IpcResponse};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    const IO_TIMEOUT: Duration = Duration::from_secs(2);

    /// Single-instance Unix domain socket IPC server.
    /// Removes any stale socket on bind (if nothing is listening) and unlinks
    /// the socket file on drop.
    pub struct UnixIpcServer {
        path: PathBuf,
        listener: UnixListener,
    }

    /// Background handle returned by [`UnixIpcServer::spawn`].
    pub struct IpcServerHandle {
        path: PathBuf,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl UnixIpcServer {
        pub fn bind(path: PathBuf) -> Result<Self, String> {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("create socket dir {}: {e}", parent.display()))?;
                }
            }
            if path.exists() {
                // If an active instance is listening, refuse to hijack the socket.
                if UnixStream::connect(&path).is_ok() {
                    return Err(format!(
                        "another TinyTiro instance is already listening at {}",
                        path.display()
                    ));
                }
                let _ = std::fs::remove_file(&path);
            }
            let listener = UnixListener::bind(&path)
                .map_err(|e| format!("bind socket {}: {e}", path.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
            Ok(Self { path, listener })
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        /// Handles a single incoming client connection (blocking).
        /// Returns the command executed.
        pub fn accept_one(
            &self,
            handler: &mut dyn FnMut(IpcRequest) -> IpcResponse,
        ) -> Result<Option<IpcCommand>, String> {
            let (stream, _) = self
                .listener
                .accept()
                .map_err(|e| format!("accept {}: {e}", self.path.display()))?;
            handle_stream(stream, handler)
        }

        /// Runs the server loop on a dedicated background thread until
        /// [`IpcServerHandle::stop`] is called or [`IpcCommand::Quit`] arrives.
        pub fn spawn(
            self,
            mut handler: impl FnMut(IpcRequest) -> IpcResponse + Send + 'static,
        ) -> Result<IpcServerHandle, String> {
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stop);
            let path = self.path.clone();
            self.listener
                .set_nonblocking(true)
                .map_err(|e| format!("set_nonblocking: {e}"))?;

            let thread = thread::spawn(move || {
                while !stop_flag.load(Ordering::Relaxed) {
                    match self.listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            if let Ok(Some(IpcCommand::Quit)) = handle_stream(stream, &mut handler) {
                                stop_flag.store(true, Ordering::Relaxed);
                                break;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(25));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(25));
                        }
                    }
                }
                // `self` drops here and removes the socket file.
            });

            Ok(IpcServerHandle {
                path,
                stop,
                thread: Some(thread),
            })
        }
    }

    impl Drop for UnixIpcServer {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    impl IpcServerHandle {
        pub fn path(&self) -> &Path {
            &self.path
        }

        pub fn stop(mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    impl Drop for IpcServerHandle {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    fn handle_stream(
        stream: UnixStream,
        handler: &mut dyn FnMut(IpcRequest) -> IpcResponse,
    ) -> Result<Option<IpcCommand>, String> {
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        let mut writer = stream
            .try_clone()
            .map_err(|e| format!("clone socket stream: {e}"))?;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("read socket: {e}"))?;
        if n == 0 {
            return Ok(None);
        }
        let (executed, resp) = match IpcRequest::from_line(&line) {
            Ok(req) => {
                let cmd = req.command.clone();
                (Some(cmd), handler(req))
            }
            Err(e) => (None, IpcResponse::err(e)),
        };
        let _ = writer.write_all(resp.to_line().as_bytes());
        let _ = writer.flush();
        Ok(executed)
    }

    /// Sends one IPC command to a Unix domain socket and parses the response line.
    pub fn send_command(path: &Path, req: &IpcRequest) -> Result<IpcResponse, String> {
        let mut stream =
            UnixStream::connect(path).map_err(|e| format!("connect {}: {e}", path.display()))?;
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        stream
            .write_all(req.to_line().as_bytes())
            .map_err(|e| format!("write socket: {e}"))?;
        stream.flush().map_err(|e| format!("flush socket: {e}"))?;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("read socket: {e}"))?;
        if line.trim().is_empty() {
            return Err("empty IPC response".into());
        }
        serde_json::from_str(line.trim()).map_err(|e| format!("parse IPC response: {e}"))
    }
}

#[cfg(windows)]
pub mod windows_client {
    use super::{IpcRequest, IpcResponse};
    use std::fs::OpenOptions;
    use std::io::{BufRead, BufReader, Write};

    pub fn send_command(pipe_name: &str, req: &IpcRequest) -> Result<IpcResponse, String> {
        let mut pipe = OpenOptions::new()
            .read(true)
            .write(true)
            .open(pipe_name)
            .map_err(|e| format!("open pipe {pipe_name}: {e}"))?;
        pipe.write_all(req.to_line().as_bytes())
            .map_err(|e| format!("write pipe: {e}"))?;
        pipe.flush().map_err(|e| format!("flush pipe: {e}"))?;
        let mut reader = BufReader::new(pipe);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("read pipe: {e}"))?;
        serde_json::from_str(line.trim()).map_err(|e| format!("parse IPC response: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_json_and_bare_commands() {
        let req = IpcRequest {
            command: IpcCommand::NextLanguage,
        };
        let line = req.to_line();
        assert!(line.ends_with('\n'));
        assert_eq!(IpcRequest::from_line(&line).unwrap(), req);
        assert_eq!(
            IpcRequest::from_line("toggle\n").unwrap().command,
            IpcCommand::Toggle
        );
        assert!(IpcRequest::from_line("bogus").is_err());

        let resp = IpcResponse::ok(Some("idle".into()), Some("en".into()));
        let parsed: IpcResponse = serde_json::from_str(&resp.to_line()).unwrap();
        assert_eq!(parsed, resp);
    }

    #[cfg(unix)]
    #[test]
    fn unix_ipc_server_roundtrip_and_cleanup() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let dir = std::env::temp_dir().join(format!(
            "tinytiro-ipc-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let sock = dir.join("tinytiro.sock");

        let toggles = Arc::new(AtomicUsize::new(0));
        let t_clone = Arc::clone(&toggles);
        let server = unix::UnixIpcServer::bind(sock.clone()).unwrap();
        // Second bind while active must fail instead of hijacking the socket.
        assert!(unix::UnixIpcServer::bind(sock.clone()).is_err());

        let handle = server
            .spawn(move |req| match req.command {
                IpcCommand::Toggle => {
                    t_clone.fetch_add(1, Ordering::SeqCst);
                    IpcResponse::ok(Some("recording".into()), Some("en".into()))
                }
                IpcCommand::Status => IpcResponse::ok(Some("idle".into()), Some("tr".into())),
                IpcCommand::Quit => IpcResponse::ok(Some("quitting".into()), None),
                _ => IpcResponse::ok(Some("idle".into()), Some("en".into())),
            })
            .unwrap();

        let r1 = unix::send_command(
            &sock,
            &IpcRequest {
                command: IpcCommand::Toggle,
            },
        )
        .unwrap();
        assert!(r1.ok);
        assert_eq!(r1.state.as_deref(), Some("recording"));
        assert_eq!(toggles.load(Ordering::SeqCst), 1);

        let r2 = unix::send_command(
            &sock,
            &IpcRequest {
                command: IpcCommand::Status,
            },
        )
        .unwrap();
        assert_eq!(r2.current_language.as_deref(), Some("tr"));

        // Invalid raw command returns ok=false without crashing the server.
        {
            use std::io::{BufRead, BufReader, Write};
            use std::os::unix::net::UnixStream;
            let mut s = UnixStream::connect(&sock).unwrap();
            s.write_all(b"invalid-cmd\n").unwrap();
            let mut line = String::new();
            BufReader::new(s).read_line(&mut line).unwrap();
            let resp: IpcResponse = serde_json::from_str(line.trim()).unwrap();
            assert!(!resp.ok);
        }

        handle.stop();
        assert!(!sock.exists(), "socket file should be removed on stop/drop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn unix_ipc_reclaims_stale_socket() {
        let dir = std::env::temp_dir().join(format!(
            "tinytiro-ipc-stale-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("tinytiro.sock");
        // Leave a stale regular file pretending to be a dead socket.
        std::fs::write(&sock, b"").unwrap();
        let server = unix::UnixIpcServer::bind(sock.clone()).unwrap();
        assert!(sock.exists());
        drop(server);
        assert!(!sock.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
