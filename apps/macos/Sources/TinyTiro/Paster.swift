import AppKit
import ApplicationServices
import Carbon
import CoreGraphics
import Foundation

enum PasteOutcome {
    case pasted
    case accessibilityDenied
    case secureInputBlocked
    case eventCreationFailed
}

/// Writes the transcript to the general pasteboard (leaving it there) and posts
/// Cmd+V with CGEvent. Never touches transcript history or files.
final class Paster {
    static func copyToClipboard(_ text: String) {
        let pasteboard = NSPasteboard.general
        pasteboard.clearContents()
        pasteboard.setString(text, forType: .string)
    }

    static func accessibilityTrusted(prompt: Bool = false) -> Bool {
        let key = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        let options = [key: prompt] as CFDictionary
        return AXIsProcessTrustedWithOptions(options)
    }

    /// Paste is asynchronous so the pasteboard write lands before Cmd+V.
    static func paste(_ text: String, completion: @escaping (PasteOutcome) -> Void) {
        copyToClipboard(text)

        guard AXIsProcessTrusted() else {
            _ = accessibilityTrusted(prompt: true)
            completion(.accessibilityDenied)
            return
        }
        if IsSecureEventInputEnabled() {
            completion(.secureInputBlocked)
            return
        }

        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
            if IsSecureEventInputEnabled() {
                completion(.secureInputBlocked)
                return
            }
            guard AXIsProcessTrusted() else {
                completion(.accessibilityDenied)
                return
            }
            guard let source = CGEventSource(stateID: .hidSystemState),
                  let keyDown = CGEvent(keyboardEventSource: source, virtualKey: 9, keyDown: true),
                  let keyUp = CGEvent(keyboardEventSource: source, virtualKey: 9, keyDown: false) else {
                completion(.eventCreationFailed)
                return
            }
            keyDown.flags = .maskCommand
            keyUp.flags = .maskCommand
            keyDown.post(tap: .cghidEventTap)
            usleep(8_000)
            keyUp.post(tap: .cghidEventTap)
            completion(.pasted)
        }
    }

    static func openAccessibilitySettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }

    static func openMicrophoneSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone") {
            NSWorkspace.shared.open(url)
        }
    }

    static func openNotificationSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.notifications") {
            NSWorkspace.shared.open(url)
        }
    }
}
