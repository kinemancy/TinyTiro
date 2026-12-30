import AppKit
import AVFoundation
import Carbon
import Foundation
import ServiceManagement
import UserNotifications

enum AppState: Equatable {
    case idle
    case recording
    case transcribing
    case error(String)

    var stateLabel: String {
        switch self {
        case .idle: return "Idle"
        case .recording: return "Recording…"
        case .transcribing: return "Transcribing…"
        case .error(let message): return "Error — \(message)"
        }
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private var statusItem: NSStatusItem?
    private let menu = NSMenu()
    private let hotKey = HotKey(id: 1)
    private let languageHotKey = HotKey(id: 2)
    private let languageHUD = LanguageHUD.shared
    private let recorder = AudioRecorder()
    private let cue = Cue.shared
    private var ipcServer: IpcServer?

    private let core: CoreBridge
    private let coreReady: Bool
    private var catalog: CatalogSnapshot
    private var coreState: CoreState
    private var language: String
    private let service: TranscriptionService
    private var cycler: LanguageCycler
    private var languageManager: LanguageManagerWindowController?
    private var languageHotKeyStatusText = "Next Language (⌥⇧Space)"
    private lazy var languageSync = LanguageSyncDebouncer { [weak self] code in
        self?.service.setLanguage(code)
    }
    private var recordingLanguage: String?
    private var state: AppState = .idle {
        didSet {
            if state != oldValue {
                updateIcon()
                refreshMenu()
            }
        }
    }
    private var hotKeyStatusText = "Shortcut: ⌥Space"
    private var hotKeyRegistered = false
    private var notificationStatus: UNAuthorizationStatus = .notDetermined

    override init() {
        let bridge = CoreBridge()
        self.core = bridge
        let snapshot = bridge.catalog()
        let initialState = bridge.state()
        self.coreReady = bridge.isValid && snapshot != nil && initialState != nil
        self.catalog = snapshot ?? .fallback
        let state = initialState ?? .fallback
        self.coreState = state
        self.language = state.config.current
        self.cycler = LanguageCycler(order: state.config.active, language: state.config.current)
        self.service = TranscriptionService(core: bridge, language: state.config.current)
        super.init()
    }

    // MARK: - Lifecycle

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.accessory)
        menu.autoenablesItems = false
        menu.delegate = self

        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        statusItem = item
        item.menu = menu
        updateIcon()
        rebuildMenu()

        recorder.onConfigurationChange = { [weak self] in
            self?.handleAudioConfigurationChange()
        }
        service.onSetupError = { [weak self] message in
            guard let self else { return }
            self.state = .error(message)
            self.cue.notify(title: "TinyTiro setup error", body: message)
        }
        cue.soundsEnabled = coreState.config.sounds

        if coreReady {
            service.setLanguage(language)
        } else {
            state = .error("Shared core failed to initialize")
            cue.notify(title: "TinyTiro setup error", body: "TinyTiro could not initialize its shared core. Reinstall or check the data folder permissions.")
        }

        registerGlobalHotKey()
        startIpcServer()
        refreshNotificationStatus()
        cue.requestAuthorizationIfNeeded { [weak self] _ in
            self?.refreshNotificationStatus()
        }
        DebugLog.log("TinyTiro launched; language=\(language); models=\(catalog.modelsDir)")

        if shouldShowOnboarding {
            // Fresh installs start with English selected; nothing is downloaded
            // until the user confirms in onboarding.
            DispatchQueue.main.async { [weak self] in
                self?.openLanguageManager(onboarding: true)
            }
        }
    }

    private var shouldShowOnboarding: Bool {
        guard coreReady, coreState.firstRun == true else { return false }
        let activePacks = Set(coreState.active.compactMap { $0.pack })
        let installed = Set(catalog.packs.filter { $0.installed }.map(\.id))
        return !activePacks.isSubset(of: installed)
    }

    func applicationWillTerminate(_ notification: Notification) {
        if case .recording = state {
            recorder.cancel()
        }
        languageSync.cancel()
        ipcServer?.stop()
        ipcServer = nil
        hotKey.unregister()
        languageHotKey.unregister()
        languageManager?.close()
        service.shutdown()
        DebugLog.log("TinyTiro terminated")
    }

    private var ipcStateName: String {
        switch state {
        case .idle: return "idle"
        case .recording: return "recording"
        case .transcribing: return "transcribing"
        case .error: return "error"
        }
    }

    private func startIpcServer() {
        let server = IpcServer { [weak self] command in
            guard let self else {
                return IpcResponsePayload(ok: false, state: nil, currentLanguage: nil, message: "shutting down")
            }
            var response = IpcResponsePayload(ok: false, state: nil, currentLanguage: nil, message: "unknown command '\(command)'")
            let run = {
                switch command {
                case "toggle":
                    self.toggleDictation()
                    response = IpcResponsePayload(ok: true, state: self.ipcStateName, currentLanguage: self.language, message: nil)
                case "start":
                    if case .idle = self.state { self.toggleDictation() }
                    response = IpcResponsePayload(ok: true, state: self.ipcStateName, currentLanguage: self.language, message: nil)
                case "stop":
                    if case .recording = self.state { self.toggleDictation() }
                    response = IpcResponsePayload(ok: true, state: self.ipcStateName, currentLanguage: self.language, message: nil)
                case "next-language", "next":
                    self.cycleLanguage()
                    response = IpcResponsePayload(ok: true, state: self.ipcStateName, currentLanguage: self.language, message: nil)
                case "status":
                    response = IpcResponsePayload(ok: true, state: self.ipcStateName, currentLanguage: self.language, message: nil)
                case "quit":
                    response = IpcResponsePayload(ok: true, state: "quitting", currentLanguage: self.language, message: nil)
                    DispatchQueue.main.async { NSApp.terminate(nil) }
                default:
                    response = IpcResponsePayload(ok: false, state: self.ipcStateName, currentLanguage: self.language, message: "unknown IPC command '\(command)'")
                }
            }
            if Thread.isMainThread {
                run()
            } else {
                DispatchQueue.main.sync(execute: run)
            }
            return response
        }
        switch server.start() {
        case .success:
            ipcServer = server
            DebugLog.log("IPC server listening at \(server.socketPath)")
        case .failure(let message):
            DebugLog.log("IPC server disabled: \(message)")
        }
    }

    // MARK: - Core state

    private func applyCoreState(_ newState: CoreState) {
        coreState = newState
        language = newState.config.current
        cycler.setOrder(newState.config.active, current: newState.config.current)
        cue.soundsEnabled = newState.config.sounds
        refreshMenu()
    }

    private func reloadFromCore() {
        if let snapshot = core.catalog() {
            catalog = snapshot
        }
        if let newState = core.state() {
            applyCoreState(newState)
        }
        refreshMenu()
    }

    private var currentLanguageInfo: LanguageInfo? {
        coreState.current ?? core.catalog()?.language(language) ?? catalog.language(language)
    }

    private var activeLanguageInfos: [LanguageInfo] {
        coreState.active
    }

    // MARK: - Hotkey

    private func registerGlobalHotKey() {
        let status = hotKey.register(keyCode: 49, modifiers: UInt32(optionKey)) { [weak self] in
            self?.toggleDictation()
        }
        if status == noErr {
            hotKeyRegistered = true
            hotKeyStatusText = "Shortcut: ⌥Space"
            DebugLog.log("registered Option+Space global hotkey")
        } else {
            hotKeyRegistered = false
            let hint = status == -9878 ? "already in use (quit the app using it or change its hotkey)" : "OSStatus \(status)"
            hotKeyStatusText = "Shortcut unavailable: \(hint)"
            let message = "Option+Space could not be registered: \(hint)."
            state = .error(message)
            cue.notify(title: "TinyTiro shortcut unavailable", body: message)
            DebugLog.log("hotkey registration failed: status=\(status)")
        }

        let languageStatus = languageHotKey.register(
            keyCode: 49,
            modifiers: UInt32(optionKey | shiftKey)
        ) { [weak self] in
            self?.cycleLanguage()
        }
        if languageStatus == noErr {
            languageHotKeyStatusText = "Next Language (⌥⇧Space)"
            DebugLog.log("registered Option+Shift+Space language hotkey")
        } else {
            let hint = languageStatus == -9878 ? "already in use" : "OSStatus \(languageStatus)"
            languageHotKeyStatusText = "Next Language (shortcut unavailable: \(hint))"
            DebugLog.log("language hotkey registration failed: status=\(languageStatus)")
            cue.notify(
                title: "TinyTiro",
                body: "Language shortcut ⌥⇧Space could not be registered (\(hint)). Use the Language menu to switch."
            )
        }
    }

    // MARK: - Language cycling

    private var isDictationBusy: Bool {
        switch state {
        case .recording, .transcribing:
            return true
        case .idle, .error:
            return false
        }
    }

    /// ⌥⇧Space handler. Ignored while recording/transcribing; rapid presses
    /// update the visible selection and persisted config immediately but
    /// coalesce the model sync so intermediate packs are never loaded.
    private func cycleLanguage() {
        let busy = isDictationBusy
        guard let requested = cycler.requestCycle(isBusy: busy) else {
            DebugLog.log("language cycle ignored (busy: \(state.stateLabel), active=\(coreState.config.active.count))")
            return
        }
        guard coreReady else { return }
        switch core.cycleNext() {
        case .success(let newState):
            let selected = newState.config.current
            applyCoreState(newState)
            if newState.config.active.count <= 1 { return }
            if let info = newState.current ?? catalog.language(selected) {
                languageHUD.show(language: info, active: newState.active)
            }
            cue.playCycleBlip()
            languageSync.request(selected)
            DebugLog.log("language cycled: \(selected) (requested \(requested))")
        case .failure(let error):
            DebugLog.log("language cycle failed: \(error.localizedDescription)")
        }
    }

    /// Single path for language changes from the menu.
    private func selectLanguage(_ code: String, fromShortcut: Bool = false) {
        guard coreState.config.active.contains(code) else { return }
        guard code != language else {
            refreshMenu()
            return
        }
        guard coreReady else { return }
        switch core.setCurrent(code) {
        case .success(let newState):
            applyCoreState(newState)
            cycler.sync(to: code)
            if fromShortcut, let info = newState.current ?? catalog.language(code) {
                languageHUD.show(language: info, active: newState.active)
                cue.playCycleBlip()
                languageSync.request(code)
            } else {
                languageSync.deliverNow(code)
            }
        case .failure(let error):
            fail("Language switch failed", notification: error.localizedDescription)
        }
    }

    private func handleAudioConfigurationChange() {
        guard case .recording = state else { return }
        stopRecording(reason: .configurationChange)
    }

    // MARK: - Dictation flow

    private func toggleDictation() {
        switch state {
        case .idle, .error:
            startRecording()
        case .recording:
            stopRecording(reason: .user)
        case .transcribing:
            // Ignore presses while transcribing in v1.
            break
        }
    }

    @objc private func menuToggleDictation() {
        toggleDictation()
    }

    private func startRecording() {
        guard state != .recording, state != .transcribing else { return }
        guard coreReady else {
            fail("Shared core unavailable", notification: "TinyTiro's shared core did not initialize.")
            return
        }
        switch AudioRecorder.authorizationStatus() {
        case .authorized:
            beginCapture()
        case .notDetermined:
            AudioRecorder.requestPermission { [weak self] granted in
                guard let self else { return }
                if granted {
                    self.beginCapture()
                } else {
                    self.fail("Microphone permission required", notification: "Allow microphone access for TinyTiro in System Settings.")
                }
            }
        default:
            fail("Microphone permission denied", notification: "Allow microphone access for TinyTiro in System Settings.")
        }
    }

    private func beginCapture() {
        do {
            try recorder.start()
            recordingLanguage = language
            state = .recording
            cue.playStartBlip()
        } catch {
            fail("Could not start recording: \(error.localizedDescription)", notification: "Microphone capture failed: \(error.localizedDescription)")
        }
    }

    private enum StopReason {
        case user
        case configurationChange
    }

    private func stopRecording(reason: StopReason) {
        guard case .recording = state else { return }
        let samples = recorder.stop()
        let lang = recordingLanguage ?? language
        recordingLanguage = nil
        cue.playStopBlip()

        let duration = Double(samples.count) / 16_000.0
        if samples.isEmpty || duration < 0.3 {
            state = .idle
            cue.notify(title: "TinyTiro", body: "No speech detected.")
            DebugLog.log("discarded short/empty recording (\(samples.count) samples)")
            return
        }
        if reason == .configurationChange {
            cue.notify(title: "TinyTiro", body: "Input device changed — transcribing what was captured.")
        }

        state = .transcribing
        service.transcribe(samples: samples, language: lang) { [weak self] result in
            guard let self else { return }
            switch result {
            case .noSpeech:
                self.state = .idle
                self.cue.notify(title: "TinyTiro", body: "No speech detected.")
            case .failure(let message):
                self.state = .error(message)
                self.cue.notify(title: "TinyTiro transcription failed", body: message)
                self.reloadFromCore()
            case .success(let text):
                Paster.paste(text) { [weak self] outcome in
                    guard let self else { return }
                    switch outcome {
                    case .pasted:
                        self.state = .idle
                        DebugLog.log("pasted transcript (\(text.utf8.count) bytes)")
                    case .accessibilityDenied:
                        let message = "Accessibility permission required — transcript is on your clipboard."
                        self.state = .error("Accessibility permission required for paste")
                        self.cue.notify(title: "TinyTiro", body: message)
                    case .secureInputBlocked:
                        let message = "Paste blocked — transcript is on your clipboard."
                        self.state = .error("Paste blocked by secure input")
                        self.cue.notify(title: "TinyTiro", body: message)
                    case .eventCreationFailed:
                        let message = "Paste failed — transcript is on your clipboard."
                        self.state = .error("Could not post paste keystroke")
                        self.cue.notify(title: "TinyTiro", body: message)
                    }
                }
            }
        }
    }

    private func fail(_ stateMessage: String, notification: String) {
        state = .error(stateMessage)
        cue.notify(title: "TinyTiro", body: notification)
        DebugLog.log("failed: \(stateMessage) — \(notification)")
    }

    // MARK: - Status icon

    private func updateIcon() {
        guard let button = statusItem?.button else { return }
        let symbol: String
        let description: String
        let tint: NSColor?
        switch state {
        case .idle:
            symbol = "mic"
            description = "TinyTiro — idle"
            tint = nil
        case .recording:
            symbol = "mic.fill"
            description = "TinyTiro — recording"
            tint = .systemRed
        case .transcribing:
            symbol = "waveform"
            description = "TinyTiro — transcribing"
            tint = .secondaryLabelColor
        case .error:
            symbol = "exclamationmark.triangle.fill"
            description = "TinyTiro — error"
            tint = .systemOrange
        }
        let image = NSImage(systemSymbolName: symbol, accessibilityDescription: description)
        image?.isTemplate = true
        button.image = image
        button.contentTintColor = tint
        button.toolTip = description
    }

    // MARK: - Menu

    func menuNeedsUpdate(_ menu: NSMenu) {
        rebuildMenu()
        refreshNotificationStatus()
    }

    private func refreshMenu() {
        if statusItem != nil {
            rebuildMenu()
        }
    }

    private func rebuildMenu() {
        menu.removeAllItems()

        // Header action / state
        let actionItem = NSMenuItem(title: "", action: nil, keyEquivalent: "")
        actionItem.target = self
        switch state {
        case .transcribing:
            actionItem.title = "Transcribing…"
            actionItem.isEnabled = false
        case .recording:
            actionItem.title = "Stop Recording (⌥Space)"
            actionItem.action = #selector(menuToggleDictation)
            actionItem.isEnabled = true
        case .idle, .error:
            actionItem.title = "Start Recording (⌥Space)"
            actionItem.action = #selector(menuToggleDictation)
            actionItem.isEnabled = true
        }
        menu.addItem(actionItem)

        let stateItem = NSMenuItem(title: "State: \(state.stateLabel)", action: nil, keyEquivalent: "")
        stateItem.isEnabled = false
        menu.addItem(stateItem)

        let shortcutItem = NSMenuItem(title: hotKeyStatusText, action: nil, keyEquivalent: "")
        shortcutItem.isEnabled = false
        menu.addItem(shortcutItem)

        menu.addItem(.separator())

        // Language picker: only active languages from core config, plus manage.
        let current = currentLanguageInfo
        let title = current.map { "Language: \($0.displayName) (\($0.shortCode))" } ?? "Language: \(language)"
        let languageItem = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        let languageMenu = NSMenu()
        languageMenu.autoenablesItems = false
        for lang in activeLanguageInfos {
            let suffix = packNeedsAttention(lang) ? " — needs download" : ""
            let item = NSMenuItem(title: "\(lang.displayName) (\(lang.shortCode))\(suffix)", action: #selector(selectLanguageFromMenu(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = lang.code
            item.state = (lang.code == language) ? .on : .off
            item.isEnabled = true
            languageMenu.addItem(item)
        }
        languageMenu.addItem(.separator())
        let nextLanguageItem = NSMenuItem(title: languageHotKeyStatusText, action: #selector(menuNextLanguage), keyEquivalent: "")
        nextLanguageItem.target = self
        nextLanguageItem.isEnabled = true
        languageMenu.addItem(nextLanguageItem)
        let manageItem = NSMenuItem(title: "Manage Languages…", action: #selector(openManageLanguages), keyEquivalent: "")
        manageItem.target = self
        manageItem.isEnabled = true
        languageMenu.addItem(manageItem)
        languageItem.submenu = languageMenu
        menu.addItem(languageItem)

        // Launch at Login (off by default; user enables it themselves)
        let loginItem = NSMenuItem(title: launchAtLoginTitle(), action: #selector(toggleLaunchAtLogin), keyEquivalent: "")
        loginItem.target = self
        loginItem.isEnabled = true
        let loginStatus = SMAppService.mainApp.status
        loginItem.state = (loginStatus == .enabled) ? .on : .off
        menu.addItem(loginItem)

        let soundItem = NSMenuItem(title: "Play Feedback Sounds", action: #selector(toggleSounds), keyEquivalent: "")
        soundItem.target = self
        soundItem.state = coreState.config.sounds ? .on : .off
        soundItem.isEnabled = true
        menu.addItem(soundItem)

        menu.addItem(.separator())

        // Permissions
        let micStatus = AudioRecorder.authorizationStatus()
        let micItem = NSMenuItem(title: "Microphone: \(microphoneStatusText(micStatus))", action: #selector(fixMicrophonePermission), keyEquivalent: "")
        micItem.target = self
        micItem.isEnabled = micStatus != .authorized
        menu.addItem(micItem)

        let axTrusted = Paster.accessibilityTrusted(prompt: false)
        let axItem = NSMenuItem(title: "Accessibility: \(axTrusted ? "Granted" : "Required — Grant…")", action: #selector(fixAccessibilityPermission), keyEquivalent: "")
        axItem.target = self
        axItem.isEnabled = !axTrusted
        menu.addItem(axItem)

        let notifItem = NSMenuItem(title: "Notifications: \(notificationStatusText(notificationStatus))", action: #selector(fixNotificationPermission), keyEquivalent: "")
        notifItem.target = self
        notifItem.isEnabled = notificationStatus != .authorized && notificationStatus != .provisional
        menu.addItem(notifItem)

        menu.addItem(.separator())

        let settingsItem = NSMenuItem(title: "Settings…", action: #selector(openManageLanguages), keyEquivalent: ",")
        settingsItem.target = self
        settingsItem.keyEquivalentModifierMask = [.command]
        settingsItem.isEnabled = true
        menu.addItem(settingsItem)

        let quitItem = NSMenuItem(title: "Quit TinyTiro", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        quitItem.keyEquivalentModifierMask = [.command]
        quitItem.target = NSApp
        quitItem.isEnabled = true
        menu.addItem(quitItem)
    }

    private func packNeedsAttention(_ language: LanguageInfo) -> Bool {
        guard let packId = language.pack, let pack = catalog.pack(packId) else { return false }
        return !pack.installed || pack.status == "corrupted"
    }

    private func launchAtLoginTitle() -> String {
        switch SMAppService.mainApp.status {
        case .requiresApproval:
            return "Launch at Login (approve in System Settings…)"
        default:
            return "Launch at Login"
        }
    }

    private func microphoneStatusText(_ status: AVAuthorizationStatus) -> String {
        switch status {
        case .authorized: return "Granted"
        case .notDetermined: return "Not Determined — Grant…"
        case .denied: return "Denied — Open Settings…"
        case .restricted: return "Restricted"
        @unknown default: return "Unknown"
        }
    }

    private func notificationStatusText(_ status: UNAuthorizationStatus) -> String {
        switch status {
        case .authorized, .provisional: return "Granted"
        case .notDetermined: return "Not Determined — Grant…"
        case .denied: return "Denied — Open Settings…"
        @unknown default: return "Unknown"
        }
    }

    private func refreshNotificationStatus() {
        cue.currentAuthorizationStatus { [weak self] status in
            guard let self else { return }
            if status != self.notificationStatus {
                self.notificationStatus = status
                self.refreshMenu()
            }
        }
    }

    // MARK: - Menu actions

    @objc private func selectLanguageFromMenu(_ sender: NSMenuItem) {
        guard let code = sender.representedObject as? String else { return }
        selectLanguage(code)
        DebugLog.log("language selected: \(code)")
    }

    @objc private func menuNextLanguage() {
        cycleLanguage()
    }

    @objc private func openManageLanguages() {
        openLanguageManager(onboarding: false)
    }

    private func openLanguageManager(onboarding: Bool) {
        if let manager = languageManager {
            manager.show(onboarding: onboarding)
            return
        }
        let manager = LanguageManagerWindowController(core: core, initialCatalog: catalog, initialState: coreState)
        manager.onStateChanged = { [weak self] newState in
            guard let self else { return }
            self.applyCoreState(newState)
            if let snapshot = self.core.catalog() {
                self.catalog = snapshot
            }
        }
        manager.onClosed = { [weak self] in
            self?.reloadFromCore()
        }
        manager.onSetupError = { [weak self] message in
            self?.fail("Language setup failed", notification: message)
        }
        languageManager = manager
        manager.show(onboarding: onboarding)
        manager.loadCatalog()
    }

    @objc private func toggleLaunchAtLogin() {
        let appService = SMAppService.mainApp
        do {
            switch appService.status {
            case .enabled:
                try appService.unregister()
            case .requiresApproval:
                openLoginItemsSettings()
            default:
                try appService.register()
            }
            DebugLog.log("launch at login toggled; status=\(appService.status.rawValue)")
            _ = core.updateConfig(["launch_at_login": appService.status == .enabled])
            reloadFromCore()
        } catch {
            fail("Launch at Login: \(error.localizedDescription)", notification: "Could not update Launch at Login: \(error.localizedDescription)")
        }
        refreshMenu()
    }

    private func openLoginItemsSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.LoginItems-Settings.extension") {
            NSWorkspace.shared.open(url)
        }
    }

    @objc private func toggleSounds() {
        let next = !coreState.config.sounds
        if case .success(let newState) = core.updateConfig(["sounds": next]) {
            applyCoreState(newState)
        }
        refreshMenu()
    }

    @objc private func fixMicrophonePermission() {
        switch AudioRecorder.authorizationStatus() {
        case .notDetermined:
            AudioRecorder.requestPermission { [weak self] _ in
                self?.refreshMenu()
            }
        case .denied, .restricted:
            Paster.openMicrophoneSettings()
        default:
            break
        }
        refreshMenu()
    }

    @objc private func fixAccessibilityPermission() {
        _ = Paster.accessibilityTrusted(prompt: true)
        Paster.openAccessibilitySettings()
        refreshMenu()
    }

    @objc private func fixNotificationPermission() {
        if notificationStatus == .denied {
            Paster.openNotificationSettings()
        } else {
            cue.requestAuthorizationIfNeeded { [weak self] _ in
                self?.refreshNotificationStatus()
            }
        }
        refreshMenu()
    }
}
