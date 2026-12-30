import AppKit
import Foundation

/// Non-activating HUD panel: borderless, transparent, never becomes key/main.
final class LanguageHUDPanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

/// Rounded pill content shown briefly when the language shortcut cycles:
/// caption, code badge + language name, and an N-aware position indicator
/// (dots for up to five active languages, "2/6" text beyond that).
final class LanguageHUDView: NSView {
    private let captionLabel = NSTextField(labelWithString: "LANGUAGE:")
    private let badgeView = NSView()
    private let codeLabel = NSTextField(labelWithString: "")
    private let nameLabel = NSTextField(labelWithString: "")
    private let positionLabel = NSTextField(labelWithString: "")
    private var dots: [NSView] = []
    private var active: [LanguageInfo] = []

    private(set) var language: LanguageInfo?
    private(set) var preferredSize = NSSize(width: 196, height: 90)

    var captionText: String { captionLabel.stringValue }
    var captionFits: Bool {
        let needed = ceil(captionLabel.attributedStringValue.size().width)
        return captionLabel.frame.width >= needed
    }
    var codeText: String { codeLabel.stringValue }
    var nameText: String { nameLabel.stringValue }
    var dotCount: Int { dots.count }
    var activeDotIndex: Int {
        guard let code = language?.code else { return 0 }
        return active.firstIndex { $0.code == code } ?? 0
    }
    var positionText: String { positionLabel.stringValue }
    var usesPositionText: Bool { !positionLabel.isHidden }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        appearance = NSAppearance(named: .darkAqua)
        wantsLayer = true
        layer?.cornerRadius = 18
        layer?.masksToBounds = true
        layer?.backgroundColor = NSColor(calibratedWhite: 0.09, alpha: 0.86).cgColor
        layer?.borderWidth = 1
        layer?.borderColor = NSColor.white.withAlphaComponent(0.14).cgColor

        captionLabel.isEditable = false
        captionLabel.isSelectable = false
        captionLabel.isBezeled = false
        captionLabel.drawsBackground = false
        captionLabel.alignment = .center
        captionLabel.attributedStringValue = NSAttributedString(
            string: "LANGUAGE:",
            attributes: [
                .font: NSFont.systemFont(ofSize: 10, weight: .semibold),
                .foregroundColor: NSColor.white.withAlphaComponent(0.55),
                .kern: 1.3,
            ]
        )
        addSubview(captionLabel)

        badgeView.wantsLayer = true
        badgeView.layer?.cornerRadius = 6
        badgeView.layer?.backgroundColor = NSColor.white.withAlphaComponent(0.16).cgColor
        addSubview(badgeView)

        codeLabel.font = .monospacedSystemFont(ofSize: 14, weight: .bold)
        codeLabel.textColor = .white
        codeLabel.alignment = .center
        badgeView.addSubview(codeLabel)

        nameLabel.font = .systemFont(ofSize: 17, weight: .semibold)
        nameLabel.textColor = .white
        nameLabel.lineBreakMode = .byClipping
        addSubview(nameLabel)

        positionLabel.font = .monospacedDigitSystemFont(ofSize: 10, weight: .medium)
        positionLabel.textColor = NSColor.white.withAlphaComponent(0.62)
        positionLabel.alignment = .center
        positionLabel.isHidden = true
        addSubview(positionLabel)

        setAccessibilityElement(true)
        setAccessibilityRole(.staticText)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func rebuildDots(count: Int) {
        for dot in dots {
            dot.removeFromSuperview()
        }
        dots.removeAll()
        guard count <= 5 else {
            positionLabel.isHidden = false
            return
        }
        positionLabel.isHidden = true
        positionLabel.stringValue = ""
        for _ in 0..<count {
            let dot = NSView()
            dot.wantsLayer = true
            dot.layer?.cornerRadius = 3
            addSubview(dot)
            dots.append(dot)
        }
    }

    func configure(language: LanguageInfo, active: [LanguageInfo]) {
        self.language = language
        self.active = active
        codeLabel.stringValue = language.shortCode
        nameLabel.stringValue = language.displayName

        let count = active.isEmpty ? 1 : active.count
        if dots.count != count || (count > 5 && positionLabel.isHidden) || (count <= 5 && !positionLabel.isHidden) {
            rebuildDots(count: count)
        }
        let activeIndex = active.firstIndex { $0.code == language.code } ?? 0
        if count <= 5 {
            for (index, dot) in dots.enumerated() {
                dot.layer?.backgroundColor = (index == activeIndex
                    ? NSColor.white.withAlphaComponent(0.95)
                    : NSColor.white.withAlphaComponent(0.26)).cgColor
            }
        } else {
            positionLabel.stringValue = "\(activeIndex + 1)/\(count)"
        }

        let captionWidth = ceil(captionLabel.intrinsicContentSize.width)
        let nameWidth = ceil(nameLabel.intrinsicContentSize.width)
        let rowWidth = max(42, ceil(codeLabel.intrinsicContentSize.width) + 16) + 9 + nameWidth
        let indicatorWidth: CGFloat
        if count <= 5 {
            indicatorWidth = CGFloat(count * 6 + max(0, count - 1) * 7)
        } else {
            indicatorWidth = ceil(positionLabel.intrinsicContentSize.width)
        }
        let contentWidth = max(captionWidth, rowWidth, indicatorWidth)
        let width = max(196, contentWidth + 48)
        preferredSize = NSSize(width: ceil(width), height: 90)

        setAccessibilityLabel("TinyTiro in \(language.displayName), \(activeIndex + 1) of \(count)")
        needsLayout = true
        layoutSubtreeIfNeeded()
    }

    override func layout() {
        super.layout()
        let w = bounds.width
        let h = bounds.height

        // Span the inner width and let the centered text field draw the caption;
        // sizing to intrinsic width can clip the trailing kern/letter.
        let captionHeight = ceil(captionLabel.intrinsicContentSize.height)
        captionLabel.frame = NSRect(
            x: 14,
            y: h - 17 - captionHeight,
            width: w - 28,
            height: captionHeight
        )

        let nameSize = nameLabel.intrinsicContentSize
        let badgeW: CGFloat = max(42, ceil(codeLabel.intrinsicContentSize.width) + 16)
        let badgeH: CGFloat = 26
        let gap: CGFloat = 9
        let rowWidth = badgeW + gap + nameSize.width
        let rowX = (w - rowWidth) / 2
        let rowY: CGFloat = 32
        badgeView.frame = NSRect(x: rowX, y: rowY, width: badgeW, height: badgeH)
        codeLabel.frame = NSRect(x: 0, y: (badgeH - 17) / 2, width: badgeW, height: 17)
        nameLabel.frame = NSRect(
            x: rowX + badgeW + gap,
            y: rowY + (badgeH - nameSize.height) / 2,
            width: nameSize.width,
            height: nameSize.height
        )

        if positionLabel.isHidden {
            let dotSize: CGFloat = 6
            let dotGap: CGFloat = 7
            let total = CGFloat(dots.count) * dotSize + CGFloat(max(0, dots.count - 1)) * dotGap
            var x = (w - total) / 2
            for dot in dots {
                dot.frame = NSRect(x: x, y: 15, width: dotSize, height: dotSize)
                x += dotSize + dotGap
            }
        } else {
            let size = positionLabel.intrinsicContentSize
            positionLabel.frame = NSRect(x: (w - size.width) / 2, y: 12, width: size.width, height: size.height)
        }
    }
}

/// Brief, non-activating HUD shown when the language shortcut cycles the
/// pinned language. Positioned bottom-center on the screen under the pointer
/// (active screen), fades out after ~1.2 s, ignores mouse clicks, and appears
/// over full-screen apps and all Spaces. Notifications stay reserved for errors.
final class LanguageHUD {
    static let shared = LanguageHUD()
    static let bottomMargin: CGFloat = 96
    private static let panelHeight: CGFloat = 90
    private static let minimumWidth: CGFloat = 196

    private var panel: LanguageHUDPanel?
    private var dismissWork: DispatchWorkItem?
    private var fadeGeneration = 0
    private let displayDuration: TimeInterval = 1.2
    private let fadeDuration: TimeInterval = 0.18

    private init() {}

    /// Builds a configured panel without ordering it on screen (used by `show`
    /// and by the headless self-test).
    static func makePanel(language: LanguageInfo, active: [LanguageInfo]) -> LanguageHUDPanel {
        let size = NSSize(width: minimumWidth, height: panelHeight)
        let panel = LanguageHUDPanel(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: true
        )
        panel.isFloatingPanel = true
        panel.becomesKeyOnlyIfNeeded = true
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.isReleasedWhenClosed = false
        panel.ignoresMouseEvents = true
        panel.animationBehavior = .none
        panel.level = .statusBar
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]

        let view = LanguageHUDView(frame: NSRect(origin: .zero, size: size))
        panel.contentView = view
        view.configure(language: language, active: active)
        panel.setContentSize(view.preferredSize)
        return panel
    }

    /// Bottom-center placement within a screen's visible frame.
    static func frame(for size: NSSize, in visibleFrame: NSRect) -> NSRect {
        NSRect(
            x: visibleFrame.midX - size.width / 2,
            y: visibleFrame.minY + bottomMargin,
            width: size.width,
            height: size.height
        )
    }

    func show(language: LanguageInfo, active: [LanguageInfo]) {
        let panel = ensurePanel()
        fadeGeneration += 1
        let generation = fadeGeneration
        dismissWork?.cancel()
        dismissWork = nil

        if let view = panel.contentView as? LanguageHUDView {
            view.configure(language: language, active: active)
            panel.setContentSize(view.preferredSize)
        }
        position(panel)
        panel.alphaValue = 1
        panel.orderFrontRegardless()
        DebugLog.log("language HUD shown: lang=\(language.code)")

        let work = DispatchWorkItem { [weak self, weak panel] in
            guard let self, let panel, self.fadeGeneration == generation else { return }
            NSAnimationContext.runAnimationGroup({ context in
                context.duration = self.fadeDuration
                panel.animator().alphaValue = 0
            }, completionHandler: { [weak self, weak panel] in
                guard let self, let panel, self.fadeGeneration == generation else { return }
                panel.orderOut(nil)
            })
        }
        dismissWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + displayDuration, execute: work)
    }

    private func ensurePanel() -> LanguageHUDPanel {
        if let panel { return panel }
        let fallback = CatalogSnapshot.fallback.languages
        let created = Self.makePanel(language: fallback[0], active: fallback)
        panel = created
        return created
    }

    private func position(_ panel: LanguageHUDPanel) {
        let mouse = NSEvent.mouseLocation
        let screen = NSScreen.screens.first { NSMouseInRect(mouse, $0.frame, false) }
            ?? NSScreen.main
            ?? NSScreen.screens.first
        guard let screen else { return }
        panel.setFrame(Self.frame(for: panel.frame.size, in: screen.visibleFrame), display: false)
    }
}
