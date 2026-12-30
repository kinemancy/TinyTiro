import Darwin
import Foundation

struct IpcError: Error, CustomStringConvertible {
    let description: String
}

struct IpcResponsePayload {
    let ok: Bool
    let state: String?
    let currentLanguage: String?
    let message: String?

    func toJSONLine() -> String {
        var obj: [String: Any] = ["ok": ok]
        if let state { obj["state"] = state }
        if let currentLanguage { obj["current_language"] = currentLanguage }
        if let message { obj["message"] = message }
        guard let data = try? JSONSerialization.data(withJSONObject: obj),
              let text = String(data: data, encoding: .utf8) else {
            return "{\"ok\":false,\"message\":\"encode error\"}\n"
        }
        return text + "\n"
    }
}

/// Single-instance Unix domain socket IPC server matching `tinytiro_desktop::ipc`.
/// Accepts JSON-line commands (`{"command":"toggle"}`) or bare tokens (`toggle`),
/// enforces mode 0600, refuses to hijack a live listener, reclaims stale sockets,
/// and removes the socket file on stop/deinit.
final class IpcServer {
    let socketPath: String
    private var listenFd: Int32 = -1
    private var running = false
    private let queue = DispatchQueue(label: "com.kinemancy.tinytiro.ipc", qos: .utility)
    private let handler: (String) -> IpcResponsePayload

    static func defaultSocketPath() -> String {
        if let override = ProcessInfo.processInfo.environment["TINYTIRO_SOCKET"], !override.isEmpty {
            return override
        }
        if let runtime = ProcessInfo.processInfo.environment["XDG_RUNTIME_DIR"], !runtime.isEmpty {
            return (runtime as NSString).appendingPathComponent("tinytiro.sock")
        }
        return (NSTemporaryDirectory() as NSString).appendingPathComponent("tinytiro.sock")
    }

    init(socketPath: String = IpcServer.defaultSocketPath(), handler: @escaping (String) -> IpcResponsePayload) {
        self.socketPath = socketPath
        self.handler = handler
    }

    deinit {
        stop()
    }

    private func canConnectExisting() -> Bool {
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        if fd < 0 { return false }
        defer { Darwin.close(fd) }
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        guard populateSunPath(&addr, socketPath) else { return false }
        let len = socklen_t(MemoryLayout<sockaddr_un>.size)
        return withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, len) == 0
            }
        }
    }

    private func populateSunPath(_ addr: inout sockaddr_un, _ path: String) -> Bool {
        let bytes = Array(path.utf8CString)
        let maxLen = MemoryLayout.size(ofValue: addr.sun_path)
        guard bytes.count <= maxLen else { return false }
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            raw.initializeMemory(as: CChar.self, repeating: 0)
            for (i, b) in bytes.enumerated() {
                raw[i] = UInt8(bitPattern: b)
            }
        }
        return true
    }

    func start() -> Result<Void, IpcError> {
        let parent = (socketPath as NSString).deletingLastPathComponent
        if !parent.isEmpty {
            try? FileManager.default.createDirectory(atPath: parent, withIntermediateDirectories: true)
        }
        if FileManager.default.fileExists(atPath: socketPath) {
            if canConnectExisting() {
                return .failure(IpcError(description: "another TinyTiro instance is already listening at \(socketPath)"))
            }
            Darwin.unlink(socketPath)
        }

        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        if fd < 0 {
            return .failure(IpcError(description: "socket() failed: errno \(errno)"))
        }

        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        guard populateSunPath(&addr, socketPath) else {
            Darwin.close(fd)
            return .failure(IpcError(description: "socket path too long: \(socketPath)"))
        }

        let len = socklen_t(MemoryLayout<sockaddr_un>.size)
        let bindResult = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(fd, $0, len)
            }
        }
        if bindResult != 0 {
            let err = errno
            Darwin.close(fd)
            return .failure(IpcError(description: "bind(\(socketPath)) failed: errno \(err)"))
        }

        _ = Darwin.chmod(socketPath, 0o600)

        if Darwin.listen(fd, 8) != 0 {
            let err = errno
            Darwin.close(fd)
            Darwin.unlink(socketPath)
            return .failure(IpcError(description: "listen() failed: errno \(err)"))
        }

        listenFd = fd
        running = true
        queue.async { [weak self] in
            self?.acceptLoop()
        }
        return .success(())
    }

    func stop() {
        let fd = listenFd
        running = false
        listenFd = -1
        if fd >= 0 {
            Darwin.shutdown(fd, SHUT_RDWR)
            Darwin.close(fd)
            Darwin.unlink(socketPath)
        }
    }

    private func acceptLoop() {
        while running {
            let fd = listenFd
            if fd < 0 { break }
            let client = Darwin.accept(fd, nil, nil)
            if client < 0 {
                if !running || errno == EBADF || errno == EINVAL {
                    break
                }
                continue
            }
            handleClient(client)
        }
    }

    private func handleClient(_ fd: Int32) {
        defer { Darwin.close(fd) }
        var buffer = [UInt8](repeating: 0, count: 4096)
        let n = Darwin.read(fd, &buffer, buffer.count)
        guard n > 0 else { return }
        let raw = String(decoding: buffer.prefix(n), as: UTF8.self)
        let line = raw.split(separator: "\n", maxSplits: 1).first.map(String.init) ?? raw
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)

        let command: String
        if let data = trimmed.data(using: .utf8),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let cmd = obj["command"] as? String {
            command = cmd
        } else {
            command = trimmed
        }

        let response = handler(command)
        let reply = Array(response.toJSONLine().utf8)
        _ = reply.withUnsafeBytes { ptr in
            Darwin.write(fd, ptr.baseAddress, reply.count)
        }
        if command == "quit" {
            stop()
        }
    }
}
