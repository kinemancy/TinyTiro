import AppKit
import AVFoundation
import Foundation

private typealias Sp = TinyTiroDesign.Spacing
private typealias Rad = TinyTiroDesign.Radius
private typealias Ty = TinyTiroDesign.Typography

/// Button that runs a closure; avoids selector/tag plumbing for dynamic rows.
final class ClosureButton: NSButton {
    private var handler: (() -> Void)?

    convenience init(title: String, handler: @escaping () -> Void) {
        self.init(frame: .zero)
        self.title = title
        self.bezelStyle = .rounded
        self.target = self
        self.action = #selector(invoke)
        self.handler = handler
    }

    @objc private func invoke() {
        handler?()
    }
}

/// Flipped document container so the scroll view starts content at the top.
final class FlippedDocumentView: NSView {
    override var isFlipped: Bool { true }
}

/// Concrete download task state. The handle owns the C cancel flag; the
/// background installer and the UI both keep it alive until completion.
final class InstallHandle {
    let cancelFlag: UnsafeMutablePointer<Int32>
    var done: UInt64 = 0
    var total: UInt64 = 0
    var cancelling = false

    init() {
        cancelFlag = UnsafeMutablePointer<Int32>.allocate(capacity: 1)
        cancelFlag.initialize(to: 0)
    }

    deinit {
        cancelFlag.deinitialize(count: 1)
        cancelFlag.deallocate()
    }

    func cancel() {
        cancelling = true
        cancelFlag.pointee = 1
    }

    var fraction: Double? {
        guard total > 0 else { return nil }
        return min(1.0, max(0.0, Double(done) / Double(total)))
    }
}

/// Onboarding and Manage Languages window. Uses the shared core for catalogue,
/// config, pack downloads and calibration; owns only presentation and audio
/// capture for setup-time language detection.
final class LanguageManagerWindowController: NSWindowController, NSWindowDelegate, NSSearchFieldDelegate {
    private let core: CoreBridge
    private var catalog: CatalogSnapshot
    private var state: CoreState
    private var onboarding = false
    private var searchText = ""
    private var expandedGroups: Set<String> = []
    private var installing: [String: InstallHandle] = [:]
    private var installErrors: [String: String] = [:]
    private var statusMessage = ""
    private var calibrationSheet: CalibrationSheetController?
    private let content = NSView()
    private let mainStack = NSStackView()
    private let bannerBox = NSBox()
    private let bannerTitle = NSTextField(labelWithString: "Welcome to TinyTiro")
    private let bannerBody = NSTextField(wrappingLabelWithString: "")
    private let permissionRow = NSStackView()
    private let activeHeader = NSTextField(labelWithString: "Active languages — cycle order")
    private let activeStack = NSStackView()
    private let searchField = NSSearchField()
    private let scrollView = NSScrollView()
    private let scrollDocument = FlippedDocumentView()
    private let documentStack = NSStackView()
    private let listStack = NSStackView()
    private let divider = NSBox()
    private let diskLabel = NSTextField(labelWithString: "")
    private let footerStatus = NSTextField(labelWithString: "")
    private let hotkeyLabel = NSTextField(labelWithString: "")
    private let detectButton = ClosureButton(title: "Detect from Voice…") {}
    private let doneButton = ClosureButton(title: "Done") {}

    private lazy var micButton: ClosureButton = ClosureButton(title: "Grant Microphone…") { [weak self] in
        AudioRecorder.requestPermission { [weak self] granted in
            self?.statusMessage = granted ? "Microphone permission granted." : "Microphone permission was not granted."
            self?.rebuildAll()
        }
    }

    private lazy var axButton: ClosureButton = ClosureButton(title: "Grant Accessibility…") { [weak self] in
        _ = Paster.accessibilityTrusted(prompt: true)
        Paster.openAccessibilitySettings()
        self?.statusMessage = "Enable TinyTiro in System Settings → Privacy & Security → Accessibility."
        self?.refreshPermissionButtons()
        self?.rebuildFooter()
    }

    var onStateChanged: ((CoreState) -> Void)?
    var onClosed: (() -> Void)?
    var onSetupError: ((String) -> Void)?

    init(core: CoreBridge, initialCatalog: CatalogSnapshot, initialState: CoreState) {
        self.core = core
        self.catalog = initialCatalog
        self.state = initialState
        let defaultSize = NSSize(width: TinyTiroDesign.Grid.narrowWidth, height: Sp.s1000 * 9)
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: defaultSize),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.title = "TinyTiro Languages"
        window.minSize = NSSize(width: TinyTiroDesign.Breakpoints.s, height: Sp.s150 * 50)
        window.setContentSize(defaultSize)
        window.isReleasedWhenClosed = false
        super.init(window: window)
        window.delegate = self
        buildLayout()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    // MARK: - Layout

    private func buildLayout() {
        guard let window else { return }
        window.contentView = content

        bannerBox.boxType = .custom
        bannerBox.cornerRadius = Rad.xlarge
        bannerBox.borderWidth = 1
        bannerBox.borderColor = NSColor.controlAccentColor.withAlphaComponent(0.35)
        bannerBox.fillColor = NSColor.controlAccentColor.withAlphaComponent(0.08)
        bannerBox.titlePosition = .noTitle
        bannerBox.contentViewMargins = NSSize(width: Sp.s150, height: Sp.s150)
        bannerTitle.font = Ty.font(size: Ty.Size.body, weight: Ty.Weight.semibold)
        bannerTitle.textColor = .labelColor
        bannerTitle.isSelectable = false
        bannerTitle.translatesAutoresizingMaskIntoConstraints = false
        bannerBody.font = Ty.font(size: Ty.Size.body, weight: Ty.Weight.regular)
        bannerBody.textColor = .labelColor
        bannerBody.isSelectable = false
        bannerBody.translatesAutoresizingMaskIntoConstraints = false
        permissionRow.orientation = .horizontal
        permissionRow.spacing = Sp.s100
        micButton.controlSize = .regular
        axButton.controlSize = .regular
        permissionRow.addArrangedSubview(micButton)
        permissionRow.addArrangedSubview(axButton)
        let bannerStack = NSStackView(views: [bannerTitle, bannerBody, permissionRow])
        bannerStack.orientation = .vertical
        bannerStack.alignment = .leading
        bannerStack.spacing = Sp.s100
        bannerStack.translatesAutoresizingMaskIntoConstraints = false
        bannerBox.contentView?.addSubview(bannerStack)
        if let bannerContent = bannerBox.contentView {
            NSLayoutConstraint.activate([
                bannerStack.leadingAnchor.constraint(equalTo: bannerContent.leadingAnchor),
                bannerStack.trailingAnchor.constraint(equalTo: bannerContent.trailingAnchor),
                bannerStack.topAnchor.constraint(equalTo: bannerContent.topAnchor),
                bannerStack.bottomAnchor.constraint(equalTo: bannerContent.bottomAnchor),
                bannerBody.widthAnchor.constraint(equalTo: bannerStack.widthAnchor),
            ])
        }

        activeHeader.font = Ty.font(size: Ty.Size.body, weight: Ty.Weight.semibold)
        activeHeader.textColor = .secondaryLabelColor
        activeStack.orientation = .vertical
        activeStack.alignment = .leading
        activeStack.spacing = Sp.s075

        searchField.placeholderString = "Search languages or packs"
        searchField.delegate = self
        searchField.sendsSearchStringImmediately = true

        scrollView.hasVerticalScroller = true
        scrollView.autohidesScrollers = true
        scrollView.borderType = .bezelBorder
        scrollView.drawsBackground = true
        scrollView.backgroundColor = .textBackgroundColor
        scrollView.translatesAutoresizingMaskIntoConstraints = false

        scrollDocument.translatesAutoresizingMaskIntoConstraints = false
        scrollView.documentView = scrollDocument

        divider.boxType = .separator
        documentStack.orientation = .vertical
        documentStack.alignment = .leading
        documentStack.spacing = Sp.s100
        documentStack.edgeInsets = NSEdgeInsets(top: Sp.s150, left: Sp.s150, bottom: Sp.s150, right: Sp.s150)
        documentStack.translatesAutoresizingMaskIntoConstraints = false
        listStack.orientation = .vertical
        listStack.alignment = .leading
        listStack.spacing = Sp.s050
        listStack.translatesAutoresizingMaskIntoConstraints = false
        documentStack.addArrangedSubview(activeHeader)
        documentStack.addArrangedSubview(activeStack)
        documentStack.addArrangedSubview(divider)
        documentStack.addArrangedSubview(listStack)
        scrollDocument.addSubview(documentStack)

        let footer = NSStackView()
        footer.orientation = .horizontal
        footer.alignment = .centerY
        footer.spacing = Sp.s150
        diskLabel.font = Ty.font(size: Ty.Size.caption, weight: Ty.Weight.regular)
        diskLabel.textColor = .secondaryLabelColor
        footerStatus.font = Ty.font(size: Ty.Size.caption, weight: Ty.Weight.regular)
        footerStatus.textColor = .secondaryLabelColor
        footerStatus.lineBreakMode = .byTruncatingTail
        footerStatus.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let spacer = NSView()
        spacer.setContentHuggingPriority(.defaultLow, for: .horizontal)
        detectButton.controlSize = .regular
        detectButton.target = self
        detectButton.action = #selector(openCalibration(_:))
        doneButton.controlSize = .regular
        doneButton.keyEquivalent = "\r"
        doneButton.bezelColor = .controlAccentColor
        doneButton.target = self
        doneButton.action = #selector(donePressed)
        footer.addArrangedSubview(diskLabel)
        footer.addArrangedSubview(footerStatus)
        footer.addArrangedSubview(spacer)
        footer.addArrangedSubview(detectButton)
        footer.addArrangedSubview(doneButton)

        mainStack.orientation = .vertical
        mainStack.alignment = .leading
        mainStack.spacing = Sp.s150
        mainStack.translatesAutoresizingMaskIntoConstraints = false
        mainStack.addArrangedSubview(bannerBox)
        hotkeyLabel.font = Ty.font(size: Ty.Size.caption, weight: Ty.Weight.regular)
        hotkeyLabel.textColor = .secondaryLabelColor
        mainStack.addArrangedSubview(hotkeyLabel)
        mainStack.addArrangedSubview(searchField)
        mainStack.addArrangedSubview(scrollView)
        mainStack.addArrangedSubview(footer)
        content.addSubview(mainStack)

        let documentWidthInset = Sp.s150 * 2
        NSLayoutConstraint.activate([
            mainStack.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: Sp.s250),
            mainStack.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -Sp.s250),
            mainStack.topAnchor.constraint(equalTo: content.topAnchor, constant: Sp.s250),
            mainStack.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -Sp.s250),
            bannerBox.widthAnchor.constraint(equalTo: mainStack.widthAnchor),
            searchField.widthAnchor.constraint(equalTo: mainStack.widthAnchor),
            scrollView.widthAnchor.constraint(equalTo: mainStack.widthAnchor),
            scrollView.heightAnchor.constraint(greaterThanOrEqualToConstant: Sp.s1000 * 3 + Sp.s250),
            footer.widthAnchor.constraint(equalTo: mainStack.widthAnchor),
            scrollDocument.leadingAnchor.constraint(equalTo: scrollView.contentView.leadingAnchor),
            scrollDocument.topAnchor.constraint(equalTo: scrollView.contentView.topAnchor),
            scrollDocument.widthAnchor.constraint(equalTo: scrollView.contentView.widthAnchor),
            documentStack.leadingAnchor.constraint(equalTo: scrollDocument.leadingAnchor),
            documentStack.trailingAnchor.constraint(equalTo: scrollDocument.trailingAnchor),
            documentStack.topAnchor.constraint(equalTo: scrollDocument.topAnchor),
            documentStack.bottomAnchor.constraint(equalTo: scrollDocument.bottomAnchor),
            activeStack.widthAnchor.constraint(equalTo: documentStack.widthAnchor, constant: -documentWidthInset),
            divider.widthAnchor.constraint(equalTo: documentStack.widthAnchor, constant: -documentWidthInset),
            listStack.widthAnchor.constraint(equalTo: documentStack.widthAnchor, constant: -documentWidthInset),
        ])

        detectButton.target = self
        detectButton.action = #selector(openCalibration(_:))
        rebuildAll()
    }

    private func clear(_ stack: NSStackView) {
        for view in stack.arrangedSubviews {
            stack.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
    }

    private func label(_ text: String, size: CGFloat = Ty.Size.body, weight: NSFont.Weight = Ty.Weight.regular, color: NSColor = .labelColor) -> NSTextField {
        let l = NSTextField(labelWithString: text)
        l.font = Ty.font(size: size, weight: weight)
        l.textColor = color
        l.lineBreakMode = .byTruncatingTail
        l.alignment = .natural
        return l
    }

    private func wrappingLabel(_ text: String, size: CGFloat, color: NSColor = .secondaryLabelColor, maxLines: Int = 2) -> NSTextField {
        let l = NSTextField(wrappingLabelWithString: text)
        l.font = Ty.font(size: size, weight: Ty.Weight.regular)
        l.textColor = color
        l.maximumNumberOfLines = maxLines
        l.lineBreakMode = .byWordWrapping
        l.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        return l
    }

    private func formatBytes(_ bytes: UInt64) -> String {
        if bytes == 0 { return "0 MB" }
        let f = ByteCountFormatter()
        f.countStyle = .file
        f.allowsNonnumericFormatting = false
        return f.string(fromByteCount: Int64(bytes))
    }

    private func rowStack(_ left: NSView, controls: [NSView]) -> NSStackView {
        let row = NSStackView()
        row.orientation = .horizontal
        row.alignment = .centerY
        row.spacing = Sp.s100
        let spacer = NSView()
        spacer.setContentHuggingPriority(.defaultLow, for: .horizontal)
        spacer.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        left.setContentHuggingPriority(.defaultLow, for: .horizontal)
        left.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        row.addArrangedSubview(left)
        row.addArrangedSubview(spacer)
        let controlsStack = NSStackView(views: controls)
        controlsStack.orientation = .horizontal
        controlsStack.alignment = .centerY
        controlsStack.spacing = Sp.s075
        row.addArrangedSubview(controlsStack)
        return row
    }

    // MARK: - Lifecycle

    func show(onboarding: Bool) {
        self.onboarding = onboarding
        if onboarding {
            window?.title = "Welcome to TinyTiro"
            bannerTitle.stringValue = "Welcome to TinyTiro"
            bannerBody.stringValue = "English is selected by default. Pick the languages you dictate in; only packs for your chosen languages are downloaded, and nothing downloads until you confirm (shared models come with the first pack). macOS will ask for Microphone and Accessibility permission the first time you dictate."
        } else {
            window?.title = "TinyTiro Languages"
        }
        bannerBox.isHidden = !onboarding
        rebuildAll()
        window?.center()
        showWindow(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    func loadCatalog() {
        reloadFromCore()
    }

    func windowWillClose(_ notification: Notification) {
        calibrationSheet?.close()
        calibrationSheet = nil
        // In-flight pack downloads keep running in the background; the manager
        // stays retained by AppDelegate so reopening shows live progress.
        onClosed?()
    }

    private func reloadFromCore() {
        if let snapshot = core.catalog() {
            catalog = snapshot
        }
        if let newState = core.state() {
            state = newState
            onStateChanged?(newState)
        }
        rebuildAll()
    }

    private func applyState(_ newState: CoreState) {
        state = newState
        onStateChanged?(newState)
    }

    // MARK: - Rebuild

    private func rebuildAll() {
        hotkeyLabel.stringValue = "Shortcuts: \(displayChord(state.config.hotkeyToggle)) to dictate · \(displayChord(state.config.hotkeyNext)) to cycle active languages. Change the order above to change cycling."
        refreshPermissionButtons()
        rebuildActive()
        rebuildList()
        rebuildFooter()
        bannerBox.isHidden = !onboarding
    }

    /// Shows permission prompt buttons only while the matching permission is missing.
    private func refreshPermissionButtons() {
        let micGranted = AudioRecorder.authorizationStatus() == .authorized
        let axGranted = Paster.accessibilityTrusted(prompt: false)
        micButton.isHidden = micGranted
        axButton.isHidden = axGranted
        permissionRow.isHidden = micGranted && axGranted
    }

    /// Renders portable chord strings like "Option+Shift+Space" with the glyphs
    /// shown in the menu bar (⌥⇧Space).
    private func displayChord(_ chord: String) -> String {
        var out = chord
        let replacements: [(String, String)] = [
            ("Option+", "⌥"), ("Shift+", "⇧"), ("Control+", "⌃"), ("Command+", "⌘"), ("Cmd+", "⌘"), ("Alt+", "⌥"),
        ]
        for (needle, glyph) in replacements {
            out = out.replacingOccurrences(of: needle, with: glyph)
        }
        return out
    }

    private func rebuildActive() {
        clear(activeStack)
        let active = state.active
        for (index, lang) in active.enumerated() {
            let activeName = lang.nativeName.caseInsensitiveCompare(lang.nameEn) == .orderedSame
                ? "\(lang.nameEn) [\(lang.code)]"
                : "\(lang.nativeName)  ·  \(lang.nameEn) [\(lang.code)]"
            let title = label("\(index + 1). \(activeName)", size: Ty.Size.body, weight: Ty.Weight.regular)
            let packName = lang.pack ?? "—"
            let packStatus = lang.pack.flatMap { catalog.pack($0) }
            var statusText: String
            var statusColor = NSColor.secondaryLabelColor
            if installing[packName] != nil {
                statusText = "Downloading…"
                statusColor = .controlAccentColor
            } else if let p = packStatus {
                switch p.status {
                case "installed": statusText = "Pack \(packName) installed"
                case "corrupted": statusText = "Pack \(packName) needs repair"; statusColor = .systemOrange
                case "missing": statusText = "Pack \(packName) missing"; statusColor = .systemOrange
                default: statusText = "Pack \(packName) \(p.status)"
                }
            } else {
                statusText = "Pack \(packName)"
            }
            var subtitleParts = [statusText]
            if let packId = lang.pack, let p = packStatus, p.installed, installing[packId] == nil {
                let sharing = active.filter { $0.code != lang.code && $0.pack == packId }
                if sharing.isEmpty {
                    subtitleParts.append("Removing frees pack \(packId)")
                } else {
                    let names = sharing.map(\.nameEn).joined(separator: ", ")
                    subtitleParts.append("Shared with \(names)")
                }
            }
            let subtitle = label(subtitleParts.joined(separator: "  ·  "), size: Ty.Size.caption, color: statusColor)
            subtitle.toolTip = subtitleParts.joined(separator: " — ")
            let left = NSStackView(views: [title, subtitle])
            left.orientation = .vertical
            left.alignment = .leading
            left.spacing = Sp.s025

            var controls: [NSView] = []
            if lang.code != state.config.current {
                let use = ClosureButton(title: "Use") { [weak self] in self?.setCurrent(lang.code) }
                use.controlSize = .regular
                use.toolTip = "Use \(lang.nameEn) for dictation"
                use.setAccessibilityLabel("Use \(lang.nameEn) for dictation")
                controls.append(use)
            } else {
                controls.append(label("Current", size: Ty.Size.caption, weight: .semibold, color: .controlAccentColor))
            }
            if let packId = lang.pack, let pack = catalog.pack(packId), (!pack.installed || pack.status == "corrupted"), installing[packId] == nil {
                let title = pack.status == "corrupted" ? "Repair" : (installErrors[packId] == nil ? "Download" : "Retry")
                let btn = ClosureButton(title: title) { [weak self] in self?.startInstall(packId) }
                btn.controlSize = .regular
                controls.append(btn)
            }
            let up = ClosureButton(title: "↑") { [weak self] in self?.moveActive(index, by: -1) }
            up.controlSize = .regular
            up.isEnabled = index > 0
            up.toolTip = "Move earlier in the language cycle"
            up.setAccessibilityLabel("Move earlier in the language cycle")
            let down = ClosureButton(title: "↓") { [weak self] in self?.moveActive(index, by: 1) }
            down.controlSize = .regular
            down.isEnabled = index < active.count - 1
            down.toolTip = "Move later in the language cycle"
            down.setAccessibilityLabel("Move later in the language cycle")
            let remove = ClosureButton(title: "Remove") { [weak self] in self?.removeActive(lang.code) }
            remove.controlSize = .regular
            remove.isEnabled = active.count > 1
            remove.hasDestructiveAction = true
            remove.toolTip = "Remove from active languages"
            remove.setAccessibilityLabel("Remove \(lang.nameEn) from active languages")
            controls.append(contentsOf: [up, down, remove])

            let row = rowStack(left, controls: controls)
            row.translatesAutoresizingMaskIntoConstraints = false
            if let controlsStack = row.arrangedSubviews.last as? NSStackView {
                controlsStack.setCustomSpacing(Sp.s150, after: down)
            }
            activeStack.addArrangedSubview(row)
            row.widthAnchor.constraint(equalTo: activeStack.widthAnchor).isActive = true
        }
    }

    private struct PackSection {
        let pack: PackInfo
        let entries: [LanguageInfo]
    }

    private func packSections() -> [PackSection] {
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        var sections: [PackSection] = []
        for pack in catalog.packs.sorted(by: { $0.id < $1.id }) {
            let all = catalog.languages
                .filter { $0.pack == pack.id }
                .sorted { a, b in
                    if a.primary != b.primary { return a.primary && !b.primary }
                    return a.nameEn.localizedCaseInsensitiveCompare(b.nameEn) == .orderedAscending
                }
            guard !all.isEmpty else { continue }
            let entries: [LanguageInfo]
            if query.isEmpty {
                entries = all
            } else if pack.id.lowercased().contains(query) {
                entries = all
            } else {
                entries = all.filter { lang in
                    lang.code.lowercased().contains(query)
                        || lang.nameEn.lowercased().contains(query)
                        || lang.nativeName.lowercased().contains(query)
                        || lang.group.lowercased().contains(query)
                        || (lang.variantLabel?.lowercased().contains(query) ?? false)
                }
            }
            if !entries.isEmpty {
                sections.append(PackSection(pack: pack, entries: entries))
            }
        }
        return sections
    }

    private func rebuildList() {
        clear(listStack)
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        let sections = packSections()
        if sections.isEmpty {
            let empty = label("No languages match “\(query)”.", size: Ty.Size.body, color: .secondaryLabelColor)
            listStack.addArrangedSubview(empty)
            return
        }
        for section in sections {
            let pack = section.pack
            let headerTitle = "Pack \(pack.id)"
            let header = label(headerTitle, size: Ty.Size.caption, weight: .bold, color: .secondaryLabelColor)
            let summary = label(packHeaderSummary(pack), size: Ty.Size.caption, color: .secondaryLabelColor)
            summary.alignment = .right
            let headerRow = rowStack(header, controls: [summary])
            headerRow.translatesAutoresizingMaskIntoConstraints = false
            listStack.addArrangedSubview(headerRow)
            headerRow.widthAnchor.constraint(equalTo: listStack.widthAnchor).isActive = true

            let entries = section.entries
            let primaryGroups = entries.filter(\.primary).map(\.group)
            var primaryGroupSet = Set(primaryGroups)
            for entry in entries where entry.primary {
                addLanguageRow(entry, pack: pack)
                let variants = entries.filter { $0.group == entry.group && !$0.primary }
                if !variants.isEmpty {
                    let key = "\(pack.id)|\(entry.group)"
                    let expanded = expandedGroups.contains(key) || !query.isEmpty
                    let toggle = ClosureButton(title: expanded ? "Variants (\(variants.count)) ▴" : "Variants (\(variants.count)) ▾") { [weak self] in
                        guard let self else { return }
                        if self.expandedGroups.contains(key) { self.expandedGroups.remove(key) } else { self.expandedGroups.insert(key) }
                        self.rebuildList()
                    }
                    toggle.controlSize = .regular
                    toggle.toolTip = "Show or hide dialect and script variants"
                    let toggleRow = NSStackView(views: [toggle])
                    toggleRow.orientation = .horizontal
                    toggleRow.edgeInsets = NSEdgeInsets(top: 0, left: Sp.s250, bottom: 0, right: 0)
                    toggleRow.translatesAutoresizingMaskIntoConstraints = false
                    listStack.addArrangedSubview(toggleRow)
                    toggleRow.widthAnchor.constraint(equalTo: listStack.widthAnchor).isActive = true
                    if expanded {
                        for variant in variants {
                            addLanguageRow(variant, pack: pack, indented: true)
                        }
                    }
                }
            }
            for entry in entries where !entry.primary && !primaryGroupSet.contains(entry.group) {
                addLanguageRow(entry, pack: pack)
                primaryGroupSet.insert(entry.group)
            }
            let spacer = NSView()
            spacer.translatesAutoresizingMaskIntoConstraints = false
            spacer.heightAnchor.constraint(equalToConstant: Sp.s075).isActive = true
            listStack.addArrangedSubview(spacer)
        }
    }

    private func packHeaderSummary(_ pack: PackInfo) -> String {
        let size = formatBytes(pack.sizeBytes)
        var parts: [String] = []
        if let handle = installing[pack.id] {
            if let f = handle.fraction {
                parts.append(handle.cancelling ? "Cancelling…" : "Downloading \(Int(f * 100))%")
            } else {
                parts.append(handle.cancelling ? "Cancelling…" : "Downloading…")
            }
        } else {
            switch pack.status {
            case "installed": parts.append("Installed")
            case "corrupted": parts.append("Needs repair")
            default: parts.append("Not installed · \(size)")
            }
        }
        if let err = installErrors[pack.id] {
            parts.append("failed: \(err)")
        }
        return parts.joined(separator: " · ")
    }

    private func addLanguageRow(_ lang: LanguageInfo, pack: PackInfo, indented: Bool = false) {
        let isActive = state.config.active.contains(lang.code)
        let titleText: String
        if lang.nativeName.caseInsensitiveCompare(lang.nameEn) == .orderedSame {
            titleText = "\(lang.nameEn) [\(lang.code)]"
        } else {
            titleText = "\(lang.nameEn) — \(lang.nativeName) [\(lang.code)]"
        }
        let title = label(titleText, size: Ty.Size.body, weight: Ty.Weight.regular)
        var detailParts: [String] = []
        if let v = lang.variantLabel { detailParts.append("Variant · \(v)") }
        let siblings = pack.languages.filter { $0.caseInsensitiveCompare(lang.code) != .orderedSame }
        let siblingNames = siblings.compactMap { catalog.language($0)?.nameEn ?? $0 }
        if !siblingNames.isEmpty {
            let shown = siblingNames.prefix(4).joined(separator: ", ")
            let more = siblingNames.count > 4 ? ", +\(siblingNames.count - 4) more" : ""
            detailParts.append("Also includes \(shown)\(more) — 0 MB extra")
        }
        let detail = wrappingLabel(detailParts.joined(separator: "  ·  "), size: Ty.Size.caption, maxLines: 2)
        if !siblingNames.isEmpty {
            detail.toolTip = "This pack also includes: \(siblingNames.joined(separator: ", ")) — no extra download."
        }
        let left = NSStackView(views: [title, detail])
        left.orientation = .vertical
        left.alignment = .leading
        left.spacing = Sp.s025
        left.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        if indented {
            left.edgeInsets = NSEdgeInsets(top: 0, left: Sp.s250, bottom: 0, right: 0)
        }

        var controls: [NSView] = []
        if let handle = installing[pack.id] {
            let fraction = handle.fraction
            let bar = NSProgressIndicator()
            bar.style = .bar
            bar.isIndeterminate = fraction == nil
            bar.minValue = 0
            bar.maxValue = 1
            bar.doubleValue = fraction ?? 0
            bar.controlSize = .regular
            bar.translatesAutoresizingMaskIntoConstraints = false
            bar.widthAnchor.constraint(equalToConstant: Sp.s150 * 10).isActive = true
            controls.append(bar)
            let pct = fraction.map { "\(Int($0 * 100))%" } ?? "…"
            let progress = label(handle.cancelling ? "Cancelling…" : "Downloading \(pct)", size: Ty.Size.caption, color: .controlAccentColor)
            controls.append(progress)
            let cancel = ClosureButton(title: "Cancel") { [weak self] in self?.cancelInstall(pack.id) }
            cancel.controlSize = .regular
            cancel.isEnabled = !handle.cancelling
            cancel.toolTip = "Cancel download of pack \(pack.id)"
            controls.append(cancel)
        } else if pack.status == "corrupted" {
            let repair = ClosureButton(title: "Repair") { [weak self] in self?.startInstall(pack.id) }
            repair.controlSize = .regular
            controls.append(repair)
        } else if !pack.installed {
            let title = installErrors[pack.id] == nil ? "Download" : "Retry"
            let download = ClosureButton(title: title) { [weak self] in self?.startInstall(pack.id) }
            download.controlSize = .regular
            download.toolTip = "Download pack \(pack.id) (\(formatBytes(pack.sizeBytes)))"
            controls.append(download)
        } else if !isActive {
            controls.append(label("Installed", size: Ty.Size.caption, color: .systemGreen))
        }

        if isActive {
            if lang.code == state.config.current {
                controls.append(label("Current", size: Ty.Size.caption, weight: .semibold, color: .controlAccentColor))
            } else {
                let use = ClosureButton(title: "Use") { [weak self] in self?.setCurrent(lang.code) }
                use.controlSize = .regular
                controls.append(use)
            }
            controls.append(label("Active", size: Ty.Size.caption, weight: .semibold, color: .secondaryLabelColor))
        } else {
            let add = ClosureButton(title: "Add") { [weak self] in self?.addLanguage(lang.code) }
            add.controlSize = .regular
            add.toolTip = "Add \(lang.nameEn) to active languages"
            controls.append(add)
        }

        let row = rowStack(left, controls: controls)
        row.translatesAutoresizingMaskIntoConstraints = false
        listStack.addArrangedSubview(row)
        row.widthAnchor.constraint(equalTo: listStack.widthAnchor).isActive = true
    }

    private func rebuildFooter() {
        let packBytes = catalog.packs.filter(\.installed).reduce(UInt64(0)) { $0 + $1.installedBytes }
        let sharedBytes = catalog.shared.filter(\.installed).reduce(UInt64(0)) { $0 + $1.installedBytes }
        diskLabel.stringValue = "Models on disk: \(formatBytes(packBytes + sharedBytes))"
        var messages: [String] = []
        if !statusMessage.isEmpty { messages.append(statusMessage) }
        if onboarding {
            if readyForDictation {
                messages.append("Ready — press Start Dictating and tap ⌥Space to dictate.")
            } else {
                messages.append("Download the current language and shared models to continue.")
            }
        }
        footerStatus.stringValue = messages.joined(separator: " · ")
        if onboarding {
            doneButton.title = "Start Dictating"
            doneButton.isEnabled = readyForDictation
        } else {
            doneButton.title = "Done"
            doneButton.isEnabled = true
        }
        detectButton.isEnabled = installing.isEmpty
    }

    private var readyForDictation: Bool {
        let shared = catalog.shared
        let sharedReady = shared.allSatisfy { $0.id == "tinylid" || $0.installed }
        guard sharedReady else { return false }
        guard let packId = state.current?.pack, let pack = catalog.pack(packId) else { return false }
        return pack.installed && pack.status != "corrupted"
    }

    // MARK: - Actions

    private func setCurrent(_ code: String) {
        switch core.setCurrent(code) {
        case .success(let newState):
            applyState(newState)
            reloadFromCore()
        case .failure(let error):
            statusMessage = error.localizedDescription
            rebuildFooter()
        }
    }

    private func addLanguage(_ code: String) {
        var codes = state.config.active
        let alreadyActive = codes.contains(code)
        if !alreadyActive {
            codes.append(code)
            switch core.setActive(codes) {
            case .success(let newState):
                applyState(newState)
                statusMessage = "Added \(catalog.language(code)?.nameEn ?? code)."
                reloadFromCore()
            case .failure(let error):
                statusMessage = error.localizedDescription
                rebuildFooter()
                return
            }
        }
        // Adding language is the user's confirmation: install its pack if needed.
        if let packId = catalog.language(code)?.pack, let pack = catalog.pack(packId),
           !pack.installed || pack.status == "corrupted" {
            startInstall(packId)
        }
    }

    private func removeActive(_ code: String) {
        guard state.config.active.count > 1 else { return }
        let removed = catalog.language(code)
        var codes = state.config.active
        codes.removeAll { $0 == code }
        switch core.setActive(codes) {
        case .success(let newState):
            let usedPacks = Set(newState.active.compactMap(\.pack))
            var appended = "Removed \(removed?.nameEn ?? code)."
            if let packId = removed?.pack, !usedPacks.contains(packId) {
                let installed = catalog.pack(packId)?.installed ?? false
                if installed {
                    switch core.removePack(packId) {
                    case .success:
                        appended += " Freed pack \(packId)."
                    case .failure(let error):
                        appended += " Pack \(packId) kept: \(error.localizedDescription)"
                    }
                } else {
                    appended += " Pack \(packId) was not installed."
                }
            } else if let packId = removed?.pack {
                appended += " Pack \(packId) kept (still used by another active language)."
            }
            statusMessage = appended
            applyState(newState)
            reloadFromCore()
        case .failure(let error):
            statusMessage = error.localizedDescription
            rebuildFooter()
        }
    }

    private func moveActive(_ index: Int, by delta: Int) {
        var codes = state.config.active
        let target = index + delta
        guard codes.indices.contains(index), codes.indices.contains(target) else { return }
        codes.swapAt(index, target)
        switch core.setActive(codes) {
        case .success(let newState):
            applyState(newState)
            reloadFromCore()
        case .failure(let error):
            statusMessage = error.localizedDescription
            rebuildFooter()
        }
    }

    private func startInstall(_ packId: String) {
        guard installing[packId] == nil else { return }
        installErrors.removeValue(forKey: packId)
        let handle = InstallHandle()
        installing[packId] = handle
        statusMessage = "Downloading pack \(packId)…"
        rebuildAll()

        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self else { return }
            let result = self.core.installPack(
                id: packId,
                withShared: true,
                progress: { [weak self] done, total in
                    DispatchQueue.main.async {
                        guard let self, let h = self.installing[packId] else { return }
                        h.done = done
                        h.total = total
                        self.rebuildList()
                        self.rebuildActive()
                    }
                },
                cancelFlag: handle.cancelFlag
            )
            DispatchQueue.main.async { [weak self] in
                self?.finishInstall(packId, handle: handle, result: result)
            }
        }
    }

    private func cancelInstall(_ packId: String) {
        guard let handle = installing[packId], !handle.cancelling else { return }
        handle.cancel()
        statusMessage = "Cancelling download of \(packId)…"
        rebuildAll()
    }

    private func finishInstall(_ packId: String, handle: InstallHandle, result: Result<Void, CoreError>) {
        installing.removeValue(forKey: packId)
        switch result {
        case .success:
            statusMessage = "Installed pack \(packId)."
        case .failure(let error):
            if handle.cancelling || error.localizedDescription == "cancelled" {
                statusMessage = "Download cancelled for \(packId); partial files removed."
            } else {
                installErrors[packId] = error.localizedDescription
                statusMessage = "Download failed: \(error.localizedDescription)"
                onSetupError?(error.localizedDescription)
            }
        }
        reloadFromCore()
    }

    @objc private func donePressed() {
        guard doneButton.isEnabled else { return }
        window?.close()
    }

    @objc private func openCalibration(_ sender: Any?) {
        guard calibrationSheet == nil else { return }
        let sheet = CalibrationSheetController(core: core, catalog: catalog)
        sheet.onConfirm = { [weak self] code in
            self?.addLanguage(code)
        }
        sheet.onClose = { [weak self] in
            self?.calibrationSheet = nil
        }
        calibrationSheet = sheet
        if let sheetWindow = sheet.window, let parent = window {
            parent.beginSheet(sheetWindow, completionHandler: nil)
        } else {
            sheet.showWindow(nil)
        }
    }

    // MARK: - Search

    func controlTextDidChange(_ obj: Notification) {
        if let field = obj.object as? NSSearchField {
            searchText = field.stringValue
            rebuildList()
        }
    }

    func controlTextDidEndEditing(_ obj: Notification) {
        if let field = obj.object as? NSSearchField {
            searchText = field.stringValue
            rebuildList()
        }
    }
}
