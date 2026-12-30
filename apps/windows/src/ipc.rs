//! Windows named-pipe IPC server and client (`\\.\pipe\tinytiro`).

#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use tinytiro_desktop::ipc::{windows_client, windows_pipe_name, IpcCommand, IpcRequest, IpcResponse};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{FlushFileBuffers, ReadFile, WriteFile, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn send_command(req: &IpcRequest) -> Result<IpcResponse, String> {
    windows_client::send_command(&windows_pipe_name(), req)
}

pub struct WinIpcServerHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl WinIpcServerHandle {
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wake blocking ConnectNamedPipe cleanly.
        let _ = send_command(&IpcRequest {
            command: IpcCommand::Status,
        });
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Spawns a single-instance named-pipe server dispatching JSON-line requests to `handler`.
pub fn spawn_server(
    mut handler: impl FnMut(IpcRequest) -> IpcResponse + Send + 'static,
) -> WinIpcServerHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let pipe_name = windows_pipe_name();

    let thread = thread::spawn(move || {
        let wide = to_wide(&pipe_name);
        while !stop_flag.load(Ordering::Relaxed) {
            unsafe {
                let handle = CreateNamedPipeW(
                    wide.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    1,
                    4096,
                    4096,
                    0,
                    std::ptr::null(),
                );
                if handle == INVALID_HANDLE_VALUE {
                    thread::sleep(std::time::Duration::from_millis(100));
                    continue;
                }
                let connected = ConnectNamedPipe(handle, std::ptr::null_mut());
                if connected != 0 && !stop_flag.load(Ordering::Relaxed) {
                    let mut buf = [0u8; 4096];
                    let mut read: u32 = 0;
                    if ReadFile(
                        handle,
                        buf.as_mut_ptr(),
                        buf.len() as u32,
                        &mut read,
                        std::ptr::null_mut(),
                    ) != 0
                        && read > 0
                    {
                        let line = String::from_utf8_lossy(&buf[..read as usize]);
                        let (should_quit, resp) = match IpcRequest::from_line(&line) {
                            Ok(req) => {
                                let quit = req.command == IpcCommand::Quit;
                                (quit, handler(req))
                            }
                            Err(e) => (false, IpcResponse::err(e)),
                        };
                        let bytes = resp.to_line().into_bytes();
                        let mut written: u32 = 0;
                        WriteFile(
                            handle,
                            bytes.as_ptr(),
                            bytes.len() as u32,
                            &mut written,
                            std::ptr::null_mut(),
                        );
                        FlushFileBuffers(handle);
                        if should_quit {
                            stop_flag.store(true, Ordering::Relaxed);
                        }
                    }
                }
                DisconnectNamedPipe(handle);
                CloseHandle(handle);
            }
        }
    });

    WinIpcServerHandle {
        stop,
        thread: Some(thread),
    }
}
