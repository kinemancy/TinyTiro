//! Unix domain socket IPC server/client reusing `tinytiro_desktop::ipc::unix`.

#![cfg(target_os = "linux")]

use tinytiro_desktop::ipc::unix::{IpcServerHandle, UnixIpcServer};
use tinytiro_desktop::ipc::{unix_socket_path, IpcRequest, IpcResponse};

pub fn send_command(req: &IpcRequest) -> Result<IpcResponse, String> {
    tinytiro_desktop::ipc::unix::send_command(&unix_socket_path(), req)
}

pub fn spawn_server(
    handler: impl FnMut(IpcRequest) -> IpcResponse + Send + 'static,
) -> Result<IpcServerHandle, String> {
    UnixIpcServer::bind(unix_socket_path())?.spawn(handler)
}
