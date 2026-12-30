import AppKit
import Carbon
import Darwin
import Foundation

private func printUsage() {
    let text = """
    TinyTiro — local hotkey dictation with tinyasr

    Usage:
      TinyTiro.app                        Launch the menu-bar app
                                          Option+Space toggles recording
                                          Option+Shift+Space cycles active languages

    Headless verification (same core-backed TranscriptionService + warm model path):
      TinyTiro --transcribe-raw FILE --lang CODE [--repeat N] [--newline] [--hold SECONDS]
          FILE is raw 16 kHz mono float32 little-endian samples.
          CODE is any language code from the bundled catalogue (en, tr, fr, de, …).
          Repeat --transcribe-raw/--lang pairs to exercise language switching in one process.
          Prints the last transcript on stdout; diagnostics on stderr.
          --hold keeps the process (and warm model) resident for SECONDS after transcribing.

    Self-tests (no UI shown):
      TinyTiro --selftest-language-cycle
      TinyTiro --selftest-hotkey-dispatch
      TinyTiro --selftest-ipc
    """
    print(text)
}

private final class ResultBox {
    var result: TranscriptionResult?
}

private func runHeadless(arguments: [String]) -> Int32 {
    var rawPaths: [String] = []
    var langCodes: [String] = []
    var repeatCount = 1
    var appendNewline = false
    var holdSeconds = 0.0

    var i = 1
    while i < arguments.count {
        let arg = arguments[i]
        switch arg {
        case "--transcribe-raw":
            guard i + 1 < arguments.count else {
                fputs("headless: --transcribe-raw needs a path\n", stderr)
                return 2
            }
            rawPaths.append(arguments[i + 1])
            i += 2
        case "--lang":
            guard i + 1 < arguments.count else {
                fputs("headless: --lang needs a code\n", stderr)
                return 2
            }
            langCodes.append(arguments[i + 1])
            i += 2
        case "--repeat":
            guard i + 1 < arguments.count, let n = Int(arguments[i + 1]), n >= 1 else {
                fputs("headless: --repeat needs a positive integer\n", stderr)
                return 2
            }
            repeatCount = n
            i += 2
        case "--hold":
            guard i + 1 < arguments.count, let seconds = Double(arguments[i + 1]), seconds >= 0 else {
                fputs("headless: --hold needs a non-negative number of seconds\n", stderr)
                return 2
            }
            holdSeconds = seconds
            i += 2
        case "--newline":
            appendNewline = true
            i += 1
        default:
            fputs("headless: unknown argument \(arg)\n", stderr)
            return 2
        }
    }

    guard !rawPaths.isEmpty, rawPaths.count == langCodes.count else {
        fputs("headless: one --lang CODE is required per --transcribe-raw\n", stderr)
        return 2
    }

    let bridge = CoreBridge()
    guard bridge.isValid, let catalog = bridge.catalog() else {
        fputs("headless: failed to initialize tinytiro-core\n", stderr)
        return 1
    }
    for code in langCodes {
        guard catalog.language(code) != nil else {
            fputs("headless: unsupported language '\(code)' (not in catalogue)\n", stderr)
            return 2
        }
    }

    let callbackQueue = DispatchQueue(label: "com.kinemancy.tinytiro.headless-callback")
    let service = TranscriptionService(core: bridge, language: langCodes[0], callbackQueue: callbackQueue)

    var finalText = ""
    var exitCode: Int32 = 0
    for (caseIndex, rawPath) in rawPaths.enumerated() {
        let language = langCodes[caseIndex]
        let data: Data
        do {
            data = try Data(contentsOf: URL(fileURLWithPath: rawPath))
        } catch {
            fputs("headless: could not read \(rawPath): \(error.localizedDescription)\n", stderr)
            exitCode = 1
            break
        }
        guard data.count % 4 == 0, !data.isEmpty else {
            fputs("headless: \(rawPath) is empty or not a multiple of 4 bytes (float32 samples)\n", stderr)
            exitCode = 1
            break
        }
        var samples = [Float](repeating: 0, count: data.count / 4)
        samples.withUnsafeMutableBytes { dst in
            data.withUnsafeBytes { src in
                dst.copyMemory(from: src)
            }
        }
        let audioSeconds = Double(samples.count) / 16_000.0
        fputs(String(format: "headless: case=%d lang=%@ samples=%d audio=%.2fs repeat=%d\n",
                     caseIndex + 1, language, samples.count, audioSeconds, repeatCount), stderr)

        for iteration in 1...repeatCount {
            let semaphore = DispatchSemaphore(value: 0)
            let box = ResultBox()
            service.transcribe(samples: samples, language: language) { result in
                box.result = result
                semaphore.signal()
            }
            semaphore.wait()
            switch box.result {
            case .success(let text):
                finalText = text
                if DebugLog.enabled {
                    fputs("headless: case \(caseIndex + 1) iteration \(iteration) success chars=\(text.count)\n", stderr)
                }
            case .noSpeech:
                finalText = ""
                if DebugLog.enabled {
                    fputs("headless: case \(caseIndex + 1) iteration \(iteration) noSpeech\n", stderr)
                }
            case .failure(let message):
                fputs("headless: case \(caseIndex + 1) iteration \(iteration) failed: \(message)\n", stderr)
                exitCode = 1
            case .none:
                fputs("headless: case \(caseIndex + 1) iteration \(iteration) returned no result\n", stderr)
                exitCode = 1
            }
            if exitCode != 0 { break }
        }
        if exitCode != 0 { break }
    }

    if holdSeconds > 0, exitCode == 0 {
        DebugLog.log("holding warm process for \(holdSeconds)s")
        Thread.sleep(forTimeInterval: holdSeconds)
    }
    service.shutdown()

    if exitCode == 0, !finalText.isEmpty {
        FileHandle.standardOutput.write(Data(finalText.utf8))
        if appendNewline {
            FileHandle.standardOutput.write(Data([0x0A]))
        }
    }
    return exitCode
}

/// Exercises the code-based language-cycle state machine, core config
/// persistence, rapid-press coalescing, and N-aware HUD configuration without
/// showing a window or touching the real user profile.
private func runLanguageCycleSelfTest() -> Int32 {
    var failures = 0
    func check(_ condition: Bool, _ label: String) {
        if condition {
            print("ok   \(label)")
        } else {
            print("FAIL \(label)")
            failures += 1
        }
    }

    setenv("TINYTIRO_NO_MIGRATE", "1", 1)
    let tempDir = FileManager.default.temporaryDirectory
        .appendingPathComponent("tinytiro-selftest-\(UUID().uuidString)", isDirectory: true)
    defer { try? FileManager.default.removeItem(at: tempDir) }

    let bridge = CoreBridge(dataDir: tempDir.path)
    guard bridge.isValid, let catalog = bridge.catalog(), let initial = bridge.state() else {
        check(false, "headless core initialized for isolated data dir")
        print("language cycle self-test: \(failures) failed")
        return 1
    }

    var defaultCycler = LanguageCycler(order: initial.config.active, language: initial.config.current)
    check(defaultCycler.order == ["en"] && defaultCycler.current == "en",
          "fresh config active list is en with current en")
    check(defaultCycler.requestCycle(isBusy: false) == nil,
          "cycle is a no-op with the default single English pack")

    var cycler = LanguageCycler(order: ["en", "tr", "fr"], language: "en")
    let first = cycler.requestCycle(isBusy: false)
    let second = cycler.requestCycle(isBusy: false)
    let third = cycler.requestCycle(isBusy: false)
    check(first == "tr" && second == "fr" && third == "en",
          "shortcut cycles English -> Türkçe -> Français -> English by code")

    let busyRecording = cycler.requestCycle(isBusy: true)
    let busyTranscribing = cycler.requestCycle(isBusy: true)
    check(busyRecording == nil && busyTranscribing == nil && cycler.current == "en" && cycler.transitions == 3,
          "cycle requests are ignored while recording or transcribing")

    cycler.sync(to: "fr")
    check(cycler.requestCycle(isBusy: false) == "en",
          "next cycle resumes from a menu-selected language")

    // N = 1 no-op, N = 4 wraps.
    var one = LanguageCycler(order: ["fr"], language: "fr")
    check(one.requestCycle(isBusy: false) == nil, "cycle is a no-op with one active language")
    var two = LanguageCycler(order: ["tr", "fr"], language: "tr")
    check(two.requestCycle(isBusy: false) == "fr" && two.requestCycle(isBusy: false) == "tr",
          "two-language cycle alternates and wraps")
    var four = LanguageCycler(order: ["en", "tr", "fr", "de"], language: "en")
    check(four.requestCycle(isBusy: false) == "tr"
          && four.requestCycle(isBusy: false) == "fr"
          && four.requestCycle(isBusy: false) == "de"
          && four.requestCycle(isBusy: false) == "en",
          "four-language cycle walks all active codes and wraps")

    // Core config persistence: selected current language survives reopening.
    if case .success = bridge.setActive(["en", "tr", "fr"]),
       case .success = bridge.setCurrent("fr") {
        let reopened = CoreBridge(dataDir: tempDir.path)
        check(reopened.state()?.config.current == "fr",
              "selected language persists in core config.json")
        reopened.shutdownForTest()
    } else {
        check(false, "core accepts setActive(en,tr,fr) and setCurrent(fr)")
    }
    if case .success = bridge.setActive(["en"]) {
        let reopened = CoreBridge(dataDir: tempDir.path)
        let state = reopened.state()
        check(state?.config.active == ["en"] && state?.config.current == "en",
              "active list persists and current falls back when removed")
        reopened.shutdownForTest()
    } else {
        check(false, "core accepts setActive(en,fr)")
    }
    bridge.shutdownForTest()

    let lock = NSLock()
    var delivered: [String] = []
    let debouncer = LanguageSyncDebouncer(
        delay: 0.15,
        queue: DispatchQueue(label: "com.kinemancy.tinytiro.selftest.debounce")
    ) { code in
        lock.lock()
        delivered.append(code)
        lock.unlock()
    }
    for target in ["tr", "fr", "en", "tr", "fr"] {
        debouncer.request(target)
    }
    Thread.sleep(forTimeInterval: 0.35)
    lock.lock()
    let burst = delivered
    lock.unlock()
    check(debouncer.requests == 5 && debouncer.deliveries == 1,
          "rapid presses coalesce (5 requests -> 1 model sync)")
    check(burst == ["fr"], "only the final language (fr) is synced after rapid presses")

    delivered.removeAll()
    debouncer.request("tr")
    Thread.sleep(forTimeInterval: 0.03)
    debouncer.deliverNow("fr")
    Thread.sleep(forTimeInterval: 0.25)
    lock.lock()
    let afterMenu = delivered
    lock.unlock()
    check(afterMenu == ["fr"], "immediate menu selection cancels pending debounced sync")

    // HUD configuration: built off-screen, never ordered front.
    _ = NSApplication.shared
    let active = catalog.languages.filter { ["en", "tr", "fr"].contains($0.code) }
        .sorted { a, b in
            let order = ["en", "tr", "fr"]
            return (order.firstIndex(of: a.code) ?? 0) < (order.firstIndex(of: b.code) ?? 0)
        }
    if let tr = catalog.language("tr") {
        let panel = LanguageHUD.makePanel(language: tr, active: active)
        let view = panel.contentView as? LanguageHUDView
        check(view?.captionText == "LANGUAGE:" && view?.captionFits == true,
              "HUD caption reads LANGUAGE: and fits without clipping")
        check(view?.language?.code == "tr" && view?.codeText == "TR" && view?.nameText == "Türkçe",
              "HUD shows code and native language name (TR / Türkçe)")
        check(view?.dotCount == 3 && view?.activeDotIndex == 1,
              "HUD position dots indicate the active language (2 of 3)")
        check(panel.styleMask.contains(.nonactivatingPanel) && !panel.canBecomeKey && !panel.canBecomeMain,
              "HUD is non-activating and cannot take keyboard focus")
        check(panel.ignoresMouseEvents, "HUD ignores mouse clicks")
        check(panel.collectionBehavior.contains(.canJoinAllSpaces)
              && panel.collectionBehavior.contains(.fullScreenAuxiliary),
              "HUD can appear on all Spaces and over full-screen apps")
        check(panel.hidesOnDeactivate == false, "HUD remains visible while app is inactive")
        check(!panel.isOpaque && panel.backgroundColor == .clear && panel.level == .statusBar,
              "HUD is transparent and floats at status-bar level")
        let screen = NSRect(x: 0, y: 0, width: 1728, height: 1055)
        let size = view?.preferredSize ?? panel.frame.size
        let frame = LanguageHUD.frame(for: size, in: screen)
        check(abs(frame.midX - screen.midX) < 0.5 && frame.minY >= screen.minY && frame.maxY <= screen.maxY,
              "HUD frame is bottom-center within the screen's visible frame")

        // N = 4 and N = 6 indicators.
        let en = catalog.language("en")!
        let fr = catalog.language("fr")!
        let de = catalog.language("de")!
        let fourActive = [en, tr, fr, de]
        let panel4 = LanguageHUD.makePanel(language: tr, active: fourActive)
        let view4 = panel4.contentView as? LanguageHUDView
        check(view4?.dotCount == 4 && view4?.activeDotIndex == 1,
              "HUD shows one dot per active language for N=4 (2 of 4)")
        let six = catalog.languages.filter(\.primary).prefix(6)
        let sixActive = Array(six)
        let panel6 = LanguageHUD.makePanel(language: sixActive[1], active: sixActive)
        let view6 = panel6.contentView as? LanguageHUDView
        check(view6?.dotCount == 0 && view6?.usesPositionText == true && view6?.positionText == "2/6",
              "HUD uses 2/6 position text beyond five active languages")
    } else {
        check(false, "catalogue contains tr")
    }

    print(failures == 0 ? "language cycle self-test: all passed" : "language cycle self-test: \(failures) failed")
    return failures == 0 ? 0 : 1
}

/// Sends a synthetic Carbon hotkey event to the application event target so
/// the handler chain can be exercised without physical key presses or
/// Accessibility permission. Verifies that ⌥Space and ⌥⇧Space reach only their
/// own callbacks (the chain must continue past a handler that returns
/// `eventNotHandledErr`).
private func runHotKeyDispatchSelfTest() -> Int32 {
    var failures = 0
    func check(_ condition: Bool, _ label: String) {
        if condition {
            print("ok   \(label)")
        } else {
            print("FAIL \(label)")
            failures += 1
        }
    }

    func sendEvent(signature: OSType, id: UInt32) {
        var event: EventRef?
        let createStatus = CreateEvent(
            kCFAllocatorDefault,
            OSType(kEventClassKeyboard),
            UInt32(kEventHotKeyPressed),
            EventTime(0),
            0,
            &event
        )
        guard createStatus == noErr, let event else {
            check(false, "could not create synthetic hotkey event (status \(createStatus))")
            return
        }
        defer { ReleaseEvent(event) }
        var hotKeyID = EventHotKeyID(signature: signature, id: id)
        _ = SetEventParameter(
            event,
            EventParamName(kEventParamDirectObject),
            EventParamType(typeEventHotKeyID),
            MemoryLayout<EventHotKeyID>.size,
            &hotKeyID
        )
        _ = SendEventToEventTarget(event, GetApplicationEventTarget())
    }

    _ = NSApplication.shared
    let dictationKey = HotKey(id: 1)
    let languageKey = HotKey(id: 2)
    var dictationCount = 0
    var languageCount = 0

    let dictStatus = dictationKey.register(keyCode: 49, modifiers: UInt32(optionKey)) {
        dictationCount += 1
    }
    let langStatus = languageKey.register(keyCode: 49, modifiers: UInt32(optionKey | shiftKey)) {
        languageCount += 1
    }
    check(dictStatus == noErr && langStatus == noErr, "both global hotkeys registered in this process")

    sendEvent(signature: 0x44494354, id: 1)
    check(dictationCount == 1 && languageCount == 0,
          "synthetic Option+Space fires only the dictation handler")

    sendEvent(signature: 0x44494354, id: 2)
    check(dictationCount == 1 && languageCount == 1,
          "synthetic Option+Shift+Space fires only the language handler")

    sendEvent(signature: 0x44494354, id: 99)
    check(dictationCount == 1 && languageCount == 1,
          "unknown hotkey id is ignored by both handlers")

    dictationKey.unregister()
    languageKey.unregister()
    check(!dictationKey.isRegistered && !languageKey.isRegistered,
          "both hotkeys unregister cleanly")

    print(failures == 0 ? "hotkey dispatch self-test: all passed" : "hotkey dispatch self-test: \(failures) failed")
    return failures == 0 ? 0 : 1
}

let arguments = CommandLine.arguments
if arguments.contains("--help") || arguments.contains("-h") {
    printUsage()
    exit(0)
}
if arguments.contains("--version") {
    print("TinyTiro 0.1.0-dev (core \(String(cString: tt_version())))")
    exit(0)
}
if arguments.contains("--transcribe-raw") {
    exit(runHeadless(arguments: arguments))
}
if arguments.contains("--selftest-language-cycle") {
    exit(runLanguageCycleSelfTest())
}
private func runIpcSelfTest() -> Int32 {
    var failures = 0
    func check(_ condition: Bool, _ label: String) {
        if condition {
            print("ok   \(label)")
        } else {
            print("FAIL \(label)")
            failures += 1
        }
    }

    func sendRaw(socketPath: String, line: String) -> [String: Any]? {
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { return nil }
        defer { Darwin.close(fd) }
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(socketPath.utf8CString)
        guard bytes.count <= MemoryLayout.size(ofValue: addr.sun_path) else { return nil }
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            raw.initializeMemory(as: CChar.self, repeating: 0)
            for (i, b) in bytes.enumerated() {
                raw[i] = UInt8(bitPattern: b)
            }
        }
        let len = socklen_t(MemoryLayout<sockaddr_un>.size)
        let rc = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, len)
            }
        }
        guard rc == 0 else { return nil }
        let out = Array((line + "\n").utf8)
        _ = out.withUnsafeBytes { Darwin.write(fd, $0.baseAddress, out.count) }
        var buf = [UInt8](repeating: 0, count: 4096)
        let n = Darwin.read(fd, &buf, buf.count)
        guard n > 0 else { return nil }
        return try? JSONSerialization.jsonObject(with: Data(buf.prefix(n))) as? [String: Any]
    }

    let tmpDir = (NSTemporaryDirectory() as NSString).appendingPathComponent("tinytiro-ipc-selftest-\(getpid())")
    try? FileManager.default.createDirectory(atPath: tmpDir, withIntermediateDirectories: true)
    let sock = (tmpDir as NSString).appendingPathComponent("tinytiro.sock")
    defer { try? FileManager.default.removeItem(atPath: tmpDir) }

    var curState = "idle"
    let langs = ["en", "tr", "fr"]
    var idx = 0

    let server = IpcServer(socketPath: sock) { cmd in
        switch cmd {
        case "toggle":
            curState = curState == "idle" ? "recording" : "idle"
            return IpcResponsePayload(ok: true, state: curState, currentLanguage: langs[idx], message: nil)
        case "start":
            curState = "recording"
            return IpcResponsePayload(ok: true, state: curState, currentLanguage: langs[idx], message: nil)
        case "stop":
            curState = "idle"
            return IpcResponsePayload(ok: true, state: curState, currentLanguage: langs[idx], message: nil)
        case "next-language":
            idx = (idx + 1) % langs.count
            return IpcResponsePayload(ok: true, state: curState, currentLanguage: langs[idx], message: nil)
        case "status":
            return IpcResponsePayload(ok: true, state: curState, currentLanguage: langs[idx], message: nil)
        default:
            return IpcResponsePayload(ok: false, state: curState, currentLanguage: langs[idx], message: "unknown")
        }
    }

    guard case .success = server.start() else {
        print("FAIL IPC server failed to start")
        return 1
    }
    check(FileManager.default.fileExists(atPath: sock), "IPC server created Unix socket")

    let dup = IpcServer(socketPath: sock) { _ in
        IpcResponsePayload(ok: false, state: nil, currentLanguage: nil, message: "dup")
    }
    if case .failure = dup.start() {
        check(true, "second IPC server refuses to hijack active socket")
    } else {
        dup.stop()
        check(false, "second IPC server hijacked active socket")
    }

    let r1 = sendRaw(socketPath: sock, line: "{\"command\":\"toggle\"}")
    check(r1?["ok"] as? Bool == true && r1?["state"] as? String == "recording" && r1?["current_language"] as? String == "en",
          "JSON toggle switches idle -> recording with live language")

    let r2 = sendRaw(socketPath: sock, line: "next-language")
    check(r2?["ok"] as? Bool == true && r2?["current_language"] as? String == "tr",
          "bare next-language advances en -> tr")

    let r3 = sendRaw(socketPath: sock, line: "{\"command\":\"status\"}")
    check(r3?["ok"] as? Bool == true && r3?["state"] as? String == "recording" && r3?["current_language"] as? String == "tr",
          "status returns live state and current_language")

    let r4 = sendRaw(socketPath: sock, line: "bogus")
    check(r4?["ok"] as? Bool == false, "unknown IPC command returns ok=false")

    server.stop()
    check(!FileManager.default.fileExists(atPath: sock), "IPC server removes socket on stop")

    print(failures == 0 ? "IPC self-test: all passed" : "IPC self-test: \(failures) failed")
    return failures == 0 ? 0 : 1
}

if arguments.contains("--selftest-hotkey-dispatch") {
    exit(runHotKeyDispatchSelfTest())
}
if arguments.contains("--selftest-ipc") {
    exit(runIpcSelfTest())
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.run()
