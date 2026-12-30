import Foundation

/// Curated language entry returned by tinytiro-core (manifest + languages.json).
struct LanguageInfo: Codable, Equatable {
    let code: String
    let nameEn: String
    let nativeName: String
    let group: String
    let primary: Bool
    let variantLabel: String?
    let pack: String?

    var shortCode: String { code.uppercased() }
    var displayName: String { nativeName }

    var labelWithVariant: String {
        if let variant = variantLabel, !variant.isEmpty {
            return "\(nameEn) — \(variant)"
        }
        return nameEn
    }
}

struct PackInfo: Codable, Equatable, Identifiable {
    let id: String
    let file: String
    let archive: String
    let archiveSha256: String
    let archiveBytes: UInt64
    let sizeBytes: UInt64
    let languages: [String]
    let status: String
    let installed: Bool
    let installedBytes: UInt64
    let active: Bool
    let downloadBytes: UInt64

    var canRemove: Bool { installed && !active }
}

struct SharedInfo: Codable, Equatable, Identifiable {
    let id: String
    let file: String
    let archive: String
    let archiveSha256: String
    let archiveBytes: UInt64
    let sizeBytes: UInt64
    let status: String
    let installed: Bool
    let installedBytes: UInt64
}

struct CatalogSnapshot: Codable {
    let languages: [LanguageInfo]
    let packs: [PackInfo]
    let shared: [SharedInfo]
    let dataDir: String
    let modelsDir: String
    let version: String
    let tinyasrVersion: UInt32

    func language(_ code: String) -> LanguageInfo? {
        languages.first { $0.code.caseInsensitiveCompare(code) == .orderedSame }
    }

    func pack(_ id: String) -> PackInfo? {
        packs.first { $0.id == id }
    }
}

struct CoreConfig: Codable, Equatable {
    var schema: Int
    var active: [String]
    var current: String
    var hotkeyToggle: String
    var hotkeyNext: String
    var sounds: Bool
    var launchAtLogin: Bool
}

struct CoreState: Codable, Equatable {
    var config: CoreConfig
    var active: [LanguageInfo]
    var current: LanguageInfo?
    var firstRun: Bool?
}

struct CalibrationCandidate: Codable, Equatable {
    let code: String
    let nameEn: String
    let nativeName: String
    let group: String
    let pack: String
    let variantLabel: String?
    let p: Float
}

struct CalibrationResponse: Codable, Equatable {
    let ok: Bool
    let candidates: [CalibrationCandidate]
    let sure: Bool
    let speechSeconds: Float?
    let error: String?
}

struct CoreError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
    init(_ message: String) { self.message = message }
}

/// Thin Swift wrapper over the shared Rust core's C ABI (tinytiro_core.h).
/// Core owns catalogue, config, model store, warm tinyasr engine and tinylid.
final class CoreBridge {
    private var handle: OpaquePointer?
    private static let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return d
    }()

    init(dataDir: String? = nil, manifestPath: String? = nil) {
        if let manifestPath {
            handle = manifestPath.withCString { tt_init_with_manifest(dataDir, $0) }
        } else if let dataDir {
            handle = dataDir.withCString { tt_init($0) }
        } else {
            handle = tt_init(nil)
        }
    }

    deinit {
        if let handle {
            tt_shutdown(handle)
        }
    }

    var isValid: Bool { handle != nil }

    private func takeString(_ ptr: UnsafeMutablePointer<CChar>?) -> String? {
        guard let ptr else { return nil }
        defer { tt_free(ptr) }
        return String(cString: ptr)
    }

    private func parseObject(_ ptr: UnsafeMutablePointer<CChar>?) -> [String: Any]? {
        guard let text = takeString(ptr), let data = text.data(using: .utf8) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    private func resultState(_ ptr: UnsafeMutablePointer<CChar>?) -> Result<CoreState, CoreError> {
        guard let obj = parseObject(ptr) else {
            return .failure(CoreError("core returned an invalid response"))
        }
        if let ok = obj["ok"] as? Bool, ok == false {
            return .failure(CoreError(obj["error"] as? String ?? "core error"))
        }
        if let state = decodeState() {
            return .success(state)
        }
        return .failure(CoreError("core did not return state"))
    }

    private func decodeState() -> CoreState? {
        guard let handle else { return nil }
        guard let text = takeString(tt_state_json(handle)), let data = text.data(using: .utf8) else { return nil }
        return try? Self.decoder.decode(CoreState.self, from: data)
    }

    func catalog() -> CatalogSnapshot? {
        guard let handle else { return nil }
        guard let text = takeString(tt_catalog_json(handle)), let data = text.data(using: .utf8) else { return nil }
        return try? Self.decoder.decode(CatalogSnapshot.self, from: data)
    }

    func state() -> CoreState? { decodeState() }

    func setActive(_ codes: [String]) -> Result<CoreState, CoreError> {
        guard let handle else { return .failure(CoreError("core is not initialized")) }
        guard let data = try? JSONSerialization.data(withJSONObject: codes),
              let json = String(data: data, encoding: .utf8) else {
            return .failure(CoreError("could not encode active languages"))
        }
        let ptr = json.withCString { tt_set_active(handle, $0) }
        return resultState(ptr)
    }

    func setCurrent(_ code: String) -> Result<CoreState, CoreError> {
        guard let handle else { return .failure(CoreError("core is not initialized")) }
        let ptr = code.withCString { tt_set_current(handle, $0) }
        return resultState(ptr)
    }

    func cycleNext() -> Result<CoreState, CoreError> {
        guard let handle else { return .failure(CoreError("core is not initialized")) }
        return resultState(tt_cycle_next(handle))
    }

    func updateConfig(_ patch: [String: Any]) -> Result<CoreState, CoreError> {
        guard let handle else { return .failure(CoreError("core is not initialized")) }
        guard let data = try? JSONSerialization.data(withJSONObject: patch),
              let json = String(data: data, encoding: .utf8) else {
            return .failure(CoreError("could not encode config patch"))
        }
        let ptr = json.withCString { tt_update_config(handle, $0) }
        return resultState(ptr)
    }

    func prepareLanguage(_ code: String) -> String? {
        guard let handle else { return "core is not initialized" }
        let ptr = code.withCString { tt_prepare_language(handle, $0) }
        guard let obj = parseObject(ptr) else { return "core returned an invalid response" }
        if let ok = obj["ok"] as? Bool, ok { return nil }
        return obj["error"] as? String ?? "could not load language pack"
    }

    func transcribe(samples: [Float], lang: String) -> [String: Any]? {
        guard let handle else { return nil }
        let ptr: UnsafeMutablePointer<CChar>? = samples.withUnsafeBufferPointer { buffer in
            lang.withCString { cLang in
                tt_transcribe(handle, buffer.baseAddress, buffer.count, cLang)
            }
        }
        return parseObject(ptr)
    }

    func calibrate(samples: [Float]) -> Result<CalibrationResponse, CoreError> {
        guard let handle else { return .failure(CoreError("core is not initialized")) }
        let ptr: UnsafeMutablePointer<CChar>? = samples.withUnsafeBufferPointer { buffer in
            tt_calibrate(handle, buffer.baseAddress, buffer.count)
        }
        guard let obj = parseObject(ptr) else {
            return .failure(CoreError("core returned an invalid calibration response"))
        }
        if let ok = obj["ok"] as? Bool, !ok {
            return .failure(CoreError(obj["error"] as? String ?? "calibration failed"))
        }
        guard let data = try? JSONSerialization.data(withJSONObject: obj),
              let response = try? Self.decoder.decode(CalibrationResponse.self, from: data) else {
            return .failure(CoreError("could not decode calibration response"))
        }
        return .success(response)
    }

    func packStatus(_ id: String) -> [String: Any]? {
        guard let handle else { return nil }
        return parseObject(id.withCString { tt_pack_status(handle, $0) })
    }

    func installPack(
        id: String,
        withShared: Bool,
        progress: (@Sendable (UInt64, UInt64) -> Void)? = nil,
        cancelFlag: UnsafeMutablePointer<Int32>? = nil
    ) -> Result<Void, CoreError> {
        guard let handle else { return .failure(CoreError("core is not initialized")) }
        final class Box {
            let cb: ((UInt64, UInt64) -> Void)?
            init(_ cb: ((UInt64, UInt64) -> Void)?) { self.cb = cb }
        }
        let box = Box(progress)
        let user = Unmanaged.passUnretained(box).toOpaque()
        let progressFn: TtProgressFn? = progress == nil ? nil : { userPtr, _packId, done, total in
            guard let userPtr else { return }
            let box = Unmanaged<Box>.fromOpaque(userPtr).takeUnretainedValue()
            box.cb?(done, total)
        }
        let ptr = id.withCString { cId in
            tt_install_pack(handle, cId, withShared ? 1 : 0, progressFn, user, cancelFlag)
        }
        guard let obj = parseObject(ptr) else {
            return .failure(CoreError("core returned an invalid response"))
        }
        if let ok = obj["ok"] as? Bool, ok { return .success(()) }
        return .failure(CoreError(obj["error"] as? String ?? "install failed"))
    }

    func installShared(
        id: String,
        progress: (@Sendable (UInt64, UInt64) -> Void)? = nil,
        cancelFlag: UnsafeMutablePointer<Int32>? = nil
    ) -> Result<Void, CoreError> {
        guard let handle else { return .failure(CoreError("core is not initialized")) }
        final class Box {
            let cb: ((UInt64, UInt64) -> Void)?
            init(_ cb: ((UInt64, UInt64) -> Void)?) { self.cb = cb }
        }
        let box = Box(progress)
        let user = Unmanaged.passUnretained(box).toOpaque()
        let progressFn: TtProgressFn? = progress == nil ? nil : { userPtr, _packId, done, total in
            guard let userPtr else { return }
            let box = Unmanaged<Box>.fromOpaque(userPtr).takeUnretainedValue()
            box.cb?(done, total)
        }
        let ptr = id.withCString { cId in
            tt_install_shared(handle, cId, progressFn, user, cancelFlag)
        }
        guard let obj = parseObject(ptr) else {
            return .failure(CoreError("core returned an invalid response"))
        }
        if let ok = obj["ok"] as? Bool, ok { return .success(()) }
        return .failure(CoreError(obj["error"] as? String ?? "install failed"))
    }

    /// Explicit shutdown for headless self-tests that reopen the same data dir.
    func shutdownForTest() {
        if let handle {
            tt_shutdown(handle)
            self.handle = nil
        }
    }

    func removePack(_ id: String) -> Result<Void, CoreError> {
        guard let handle else { return .failure(CoreError("core is not initialized")) }
        let ptr = id.withCString { tt_remove_pack(handle, $0) }
        guard let obj = parseObject(ptr) else {
            return .failure(CoreError("core returned an invalid response"))
        }
        if let ok = obj["ok"] as? Bool, ok { return .success(()) }
        return .failure(CoreError(obj["error"] as? String ?? "remove failed"))
    }
}

extension CatalogSnapshot {
    /// Minimal offline fallback used only if core initialization fails, so the
    /// menu can still show an actionable error instead of crashing.
    static let fallback = CatalogSnapshot(
        languages: [
            LanguageInfo(code: "en", nameEn: "English", nativeName: "English", group: "en", primary: true, variantLabel: nil, pack: "en-ru-uk"),
            LanguageInfo(code: "tr", nameEn: "Turkish", nativeName: "Türkçe", group: "tr", primary: true, variantLabel: nil, pack: "tr-az"),
            LanguageInfo(code: "fr", nameEn: "French", nativeName: "Français", group: "fr", primary: true, variantLabel: nil, pack: "fr-de"),
        ],
        packs: [], shared: [], dataDir: "", modelsDir: "", version: "0.1.0-dev", tinyasrVersion: 0
    )
}

extension CoreState {
    static let fallback = CoreState(
        config: CoreConfig(schema: 1, active: ["en"], current: "en",
                           hotkeyToggle: "Option+Space", hotkeyNext: "Option+Shift+Space",
                           sounds: true, launchAtLogin: false),
        active: CatalogSnapshot.fallback.languages,
        current: CatalogSnapshot.fallback.languages[0],
        firstRun: false
    )
}

/// Opt-in debug diagnostics (TINYTIRO_DEBUG=1).
/// Never logs transcript text.
enum DebugLog {
    static let enabled: Bool = {
        let env = ProcessInfo.processInfo.environment
        return env["TINYTIRO_DEBUG"] == "1"
    }()

    static func log(_ message: @autoclosure () -> String) {
        guard enabled else { return }
        let line = "[TinyTiro] \(message())\n"
        FileHandle.standardError.write(Data(line.utf8))
    }
}

func monotonicMilliseconds() -> Double {
    var ts = timespec()
    clock_gettime(CLOCK_MONOTONIC, &ts)
    return Double(ts.tv_sec) * 1000.0 + Double(ts.tv_nsec) / 1_000_000.0
}
