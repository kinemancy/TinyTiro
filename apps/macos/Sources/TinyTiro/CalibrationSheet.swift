import AppKit
import AVFoundation
import Foundation

private typealias Sp = TinyTiroDesign.Spacing
private typealias Ty = TinyTiroDesign.Typography

/// Setup-only spoken-language calibration sheet. Records one short clip in
/// memory (never written or logged), asks tinytiro-core for ranked language
/// groups, lets the user confirm or pick manually, and only then reports the
/// chosen code back so the manager can add it and start a download.
final class CalibrationSheetController: NSWindowController, NSWindowDelegate {
    private let core: CoreBridge
    private var catalog: CatalogSnapshot
    private let recorder = AudioRecorder()
    private let statusLabel = NSTextField(wrappingLabelWithString: "")
    private let timerLabel = NSTextField(labelWithString: "0.0 s")
    private let recordButton = ClosureButton(title: "Start Recording") {}
    private let downloadButton = ClosureButton(title: "Download Calibration Model") {}
    private let candidatesTitle = NSTextField(labelWithString: "Detected language (top 3):")
    private let candidatesStack = NSStackView()
    private let manualTitle = NSTextField(labelWithString: "Not listed? Pick manually:")
    private let manualPopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let confirmButton = ClosureButton(title: "Add Selected Language") {}
    private var recording = false
    private var processing = false
    private var recordStarted: Date?
    private var recordTimer: Timer?
    private var candidates: [CalibrationCandidate] = []
    private var selectedCode: String?
    private var primaries: [LanguageInfo] = []

    var onConfirm: ((String) -> Void)?
    var onClose: (() -> Void)?
    private var closed = false

    init(core: CoreBridge, catalog: CatalogSnapshot) {
        self.core = core
        self.catalog = catalog
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: Sp.s1000 * 7, height: Sp.s1000 * 4),
            styleMask: [.titled, .closable],
            backing: .buffered,
            defer: false
        )
        window.title = "Detect Language from Voice"
        window.isReleasedWhenClosed = false
        super.init(window: window)
        window.delegate = self
        buildUI()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func buildUI() {
        guard let window else { return }
        let content = NSView()
        window.contentView = content

        let intro = NSTextField(wrappingLabelWithString: "Say a natural sentence (8–10 seconds) in the language you want to add. Recording stays in memory and is discarded after detection. Nothing is added or downloaded until you confirm.")
        intro.font = Ty.font(size: Ty.Size.body, weight: Ty.Weight.regular)

        let limits = NSTextField(wrappingLabelWithString: "One clip = one language. Close pairs (Türkçe/Azərbaycanca, Русский/Українська, Norsk/Dansk/Svenska) and short clips are less reliable — that is why you confirm.")
        limits.font = Ty.font(size: Ty.Size.caption, weight: Ty.Weight.regular)
        limits.textColor = .secondaryLabelColor

        statusLabel.font = Ty.font(size: Ty.Size.body, weight: Ty.Weight.semibold)
        statusLabel.stringValue = initialStatus()
        statusLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        timerLabel.font = .monospacedDigitSystemFont(ofSize: Ty.Size.body, weight: Ty.Weight.regular)
        timerLabel.alignment = .right
        timerLabel.setContentHuggingPriority(.required, for: .horizontal)

        recordButton.controlSize = .regular
        recordButton.bezelColor = .controlAccentColor
        recordButton.target = self
        recordButton.action = #selector(toggleRecording)
        downloadButton.controlSize = .regular
        downloadButton.target = self
        downloadButton.action = #selector(downloadCalibrationModel)
        downloadButton.isHidden = calibrationModelReady

        let recordRow = NSStackView(views: [recordButton, timerLabel, downloadButton])
        recordRow.orientation = .horizontal
        recordRow.alignment = .centerY
        recordRow.spacing = Sp.s150

        candidatesTitle.font = Ty.font(size: Ty.Size.caption, weight: Ty.Weight.semibold)
        candidatesTitle.textColor = .secondaryLabelColor
        candidatesTitle.isHidden = true

        candidatesStack.orientation = .vertical
        candidatesStack.alignment = .leading
        candidatesStack.spacing = Sp.s075
        candidatesStack.isHidden = true

        manualTitle.font = Ty.font(size: Ty.Size.caption, weight: Ty.Weight.regular)
        manualTitle.textColor = .secondaryLabelColor
        primaries = catalog.languages
            .filter(\.primary)
            .sorted { $0.nameEn.localizedCaseInsensitiveCompare($1.nameEn) == .orderedAscending }
        manualPopup.addItem(withTitle: "Choose a language…")
        for lang in primaries {
            manualPopup.addItem(withTitle: "\(lang.nameEn) — \(lang.nativeName) [\(lang.code)]")
        }
        manualPopup.target = self
        manualPopup.action = #selector(manualPicked)

        confirmButton.controlSize = .regular
        confirmButton.keyEquivalent = "\r"
        confirmButton.target = self
        confirmButton.action = #selector(confirmPressed)
        confirmButton.isEnabled = false

        let cancelButton = ClosureButton(title: "Cancel") { [weak self] in self?.closeSheet() }
        cancelButton.controlSize = .regular
        let buttonRow = NSStackView(views: [NSView(), cancelButton, confirmButton])
        buttonRow.orientation = .horizontal
        buttonRow.spacing = Sp.s100
        buttonRow.distribution = .fill
        buttonRow.arrangedSubviews[0].setContentHuggingPriority(.defaultLow, for: .horizontal)

        let stack = NSStackView(views: [intro, limits, statusLabel, recordRow, candidatesTitle, candidatesStack, manualTitle, manualPopup, buttonRow])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = Sp.s150
        stack.translatesAutoresizingMaskIntoConstraints = false
        content.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: Sp.s250),
            stack.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -Sp.s250),
            stack.topAnchor.constraint(equalTo: content.topAnchor, constant: Sp.s250),
            stack.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -Sp.s250),
            intro.widthAnchor.constraint(equalTo: stack.widthAnchor),
            limits.widthAnchor.constraint(equalTo: stack.widthAnchor),
            statusLabel.widthAnchor.constraint(equalTo: stack.widthAnchor),
            candidatesStack.widthAnchor.constraint(equalTo: stack.widthAnchor),
            manualPopup.widthAnchor.constraint(equalTo: stack.widthAnchor),
            buttonRow.widthAnchor.constraint(equalTo: stack.widthAnchor),
        ])
        content.layoutSubtreeIfNeeded()
        resizeToFit(stack: stack)
        updatePrimaryAction()
    }

    private func formatBytes(_ bytes: UInt64) -> String {
        if bytes == 0 { return "0 MB" }
        let f = ByteCountFormatter()
        f.countStyle = .file
        f.allowsNonnumericFormatting = false
        return f.string(fromByteCount: Int64(bytes))
    }

    /// Sizes the sheet to the current content so there is no empty bottom area.
    private func resizeToFit(stack explicitStack: NSStackView? = nil) {
        guard let window, let content = window.contentView else { return }
        let stack = explicitStack ?? (content.subviews.first as? NSStackView)
        guard let stack else { return }
        content.layoutSubtreeIfNeeded()
        stack.layoutSubtreeIfNeeded()
        let needed = stack.fittingSize.height + Sp.s250 * 2
        let width = content.bounds.width > 0 ? content.bounds.width : Sp.s1000 * 7
        window.setContentSize(NSSize(width: width, height: max(needed, Sp.s1000 * 2 + Sp.s500)))
        content.layoutSubtreeIfNeeded()
    }

    /// Keeps exactly one accent/default primary action: confirm when a language is
    /// selectable, otherwise Start Recording.
    private func updatePrimaryAction() {
        let confirmPrimary = confirmButton.isEnabled
        confirmButton.bezelColor = confirmPrimary ? .controlAccentColor : nil
        recordButton.bezelColor = confirmPrimary ? nil : .controlAccentColor
    }

    private var calibrationModelReady: Bool {
        let lid = catalog.shared.first { $0.id == "tinylid" }?.installed ?? false
        let vad = catalog.shared.first { $0.id == "silero-vad" }?.installed ?? false
        return lid && vad
    }

    private func initialStatus() -> String {
        calibrationModelReady
            ? "Ready when you are. Press Start Recording and speak naturally."
            : "Calibration needs the shared tinylid model and Silero VAD (about 5 MB). Download them first."
    }

    private func refreshCalibrationModelState() {
        catalog = core.catalog() ?? catalog
        downloadButton.isHidden = calibrationModelReady
        if calibrationModelReady {
            statusLabel.stringValue = "Calibration model ready. Press Start Recording and speak naturally."
        }
    }

    // MARK: - Recording

    @objc private func toggleRecording() {
        guard !processing else { return }
        if recording {
            stopRecording()
        } else {
            startRecording()
        }
    }

    private func startRecording() {
        guard calibrationModelReady else {
            statusLabel.stringValue = "Download the calibration model first."
            return
        }
        let proceed = { [weak self] in
            guard let self else { return }
            do {
                try self.recorder.start()
                self.recording = true
                self.recordStarted = Date()
                self.recordButton.title = "Stop Recording"
                self.statusLabel.stringValue = "Recording… speak naturally in the language you want to add."
                self.selectedCode = nil
                self.confirmButton.isEnabled = false
                self.candidatesTitle.isHidden = true
                self.candidatesStack.isHidden = true
                self.candidatesStack.arrangedSubviews.forEach { $0.isHidden = true }
                self.updatePrimaryAction()
                self.resizeToFit()
                self.recordTimer?.invalidate()
                self.recordTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                    guard let self, let started = self.recordStarted else { return }
                    let elapsed = Date().timeIntervalSince(started)
                    self.timerLabel.stringValue = String(format: "%.1f s", elapsed)
                    if elapsed >= 15.0 {
                        self.stopRecording()
                    }
                }
            } catch {
                self.statusLabel.stringValue = "Could not start recording: \(error.localizedDescription)"
            }
        }
        switch AudioRecorder.authorizationStatus() {
        case .authorized:
            proceed()
        case .notDetermined:
            AudioRecorder.requestPermission { granted in
                if granted {
                    proceed()
                } else {
                    self.statusLabel.stringValue = "Microphone permission is required for voice detection."
                }
            }
        default:
            statusLabel.stringValue = "Microphone permission denied — allow access in System Settings or pick a language manually."
        }
    }

    private func stopRecording() {
        guard recording else { return }
        recording = false
        recordTimer?.invalidate()
        recordTimer = nil
        recordButton.title = "Start Recording"
        let samples = recorder.stop()
        let seconds = Double(samples.count) / 16_000.0
        timerLabel.stringValue = String(format: "%.1f s", seconds)
        guard seconds >= 0.5 else {
            statusLabel.stringValue = "That clip was too short. Record about 8–10 seconds of natural speech."
            return
        }
        statusLabel.stringValue = "Analyzing \(String(format: "%.1f", seconds)) s of speech…"
        processing = true
        recordButton.isEnabled = false
        downloadButton.isEnabled = false
        updatePrimaryAction()
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self else { return }
            let result = self.core.calibrate(samples: samples)
            DispatchQueue.main.async {
                self.handleCalibration(result)
            }
        }
    }

    private func handleCalibration(_ result: Result<CalibrationResponse, CoreError>) {
        processing = false
        recordButton.isEnabled = true
        downloadButton.isEnabled = true
        switch result {
        case .failure(let error):
            statusLabel.stringValue = "Detection failed: \(error.localizedDescription)"
            confirmButton.isEnabled = selectedCode != nil
            updatePrimaryAction()
        case .success(let response):
            let speech = response.speechSeconds ?? 0
            if speech < 3.0 {
                statusLabel.stringValue = String(format: "Only %.1f s of speech detected — record a longer sentence (about 8–10 s) and try again.", speech)
                showCandidates([], sure: false, allowConfirm: false)
                return
            }
            if response.candidates.isEmpty {
                statusLabel.stringValue = "Not sure — pick manually from the list."
                showCandidates([], sure: false, allowConfirm: false)
                return
            }
            if response.sure {
                let top = response.candidates[0]
                statusLabel.stringValue = String(format: "Sounds like %@ (%@) — %.0f%% confident. Confirm to add it.", top.nameEn, top.nativeName, top.p * 100)
            } else {
                statusLabel.stringValue = "Not sure — confirm the best guess below or pick manually."
            }
            showCandidates(response.candidates, sure: response.sure, allowConfirm: true)
        }
    }

    private func showCandidates(_ list: [CalibrationCandidate], sure: Bool, allowConfirm: Bool) {
        candidates = list
        for view in candidatesStack.arrangedSubviews {
            candidatesStack.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        selectedCode = nil
        manualPopup.selectItem(at: 0)
        guard !list.isEmpty else {
            candidatesTitle.isHidden = true
            candidatesStack.isHidden = true
            confirmButton.isEnabled = false
            updatePrimaryAction()
            resizeToFit()
            return
        }
        for (index, c) in list.enumerated() {
            let pct = Int((c.p * 100).rounded())
            let packNote: String
            if let pack = catalog.pack(c.pack) {
                packNote = pack.installed ? "pack ready" : "downloads \(formatBytes(pack.sizeBytes))"
            } else {
                packNote = ""
            }
            let title = "\(c.nameEn) — \(c.nativeName) [\(c.code)]  ·  \(pct)%"
                + (packNote.isEmpty ? "" : "  ·  \(packNote)")
            let button = NSButton(radioButtonWithTitle: title, target: self, action: #selector(candidatePicked(_:)))
            button.tag = index
            button.state = index == 0 ? .on : .off
            candidatesStack.addArrangedSubview(button)
        }
        candidatesTitle.isHidden = false
        candidatesStack.isHidden = false
        // Default selection is the top candidate once the user confirms.
        if let top = list.first {
            selectedCode = top.code
        }
        confirmButton.isEnabled = allowConfirm && selectedCode != nil
        updatePrimaryAction()
        resizeToFit()
    }

    @objc private func candidatePicked(_ sender: NSButton) {
        guard candidates.indices.contains(sender.tag) else { return }
        for view in candidatesStack.arrangedSubviews {
            if let b = view as? NSButton {
                b.state = b === sender ? .on : .off
            }
        }
        selectedCode = candidates[sender.tag].code
        manualPopup.selectItem(at: 0)
        confirmButton.isEnabled = true
        updatePrimaryAction()
    }

    @objc private func manualPicked() {
        let index = manualPopup.indexOfSelectedItem
        guard index > 0, primaries.indices.contains(index - 1) else {
            if selectedCode == nil { confirmButton.isEnabled = false }
            updatePrimaryAction()
            return
        }
        selectedCode = primaries[index - 1].code
        for view in candidatesStack.arrangedSubviews {
            if let b = view as? NSButton { b.state = .off }
        }
        confirmButton.isEnabled = true
        updatePrimaryAction()
    }

    @objc private func downloadCalibrationModel() {
        downloadButton.isEnabled = false
        downloadButton.isHidden = true
        statusLabel.stringValue = "Downloading calibration model…"
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self else { return }
            var errorMessage: String?
            for id in ["silero-vad", "tinylid"] {
                if self.catalog.shared.first(where: { $0.id == id })?.installed == true { continue }
                if case .failure(let error) = self.core.installShared(id: id, progress: nil, cancelFlag: nil) {
                    errorMessage = error.localizedDescription
                    break
                }
            }
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.catalog = self.core.catalog() ?? self.catalog
                self.downloadButton.isHidden = self.calibrationModelReady
                self.downloadButton.isEnabled = true
                if let errorMessage {
                    self.statusLabel.stringValue = "Download failed: \(errorMessage)"
                } else {
                    self.refreshCalibrationModelState()
                }
            }
        }
    }

    @objc private func confirmPressed() {
        guard let code = selectedCode else { return }
        onConfirm?(code)
        closeSheet()
    }

    private func closeSheet() {
        guard !closed else { return }
        closed = true
        recordTimer?.invalidate()
        if recording {
            recorder.cancel()
            recording = false
        }
        if let window, let parent = window.sheetParent {
            parent.endSheet(window)
        } else {
            window?.close()
        }
        onClose?()
    }

    func windowWillClose(_ notification: Notification) {
        recordTimer?.invalidate()
        if recording {
            recorder.cancel()
            recording = false
        }
        if !closed {
            closed = true
            onClose?()
        }
    }
}
