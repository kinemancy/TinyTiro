import AppKit
import Foundation
import UserNotifications

/// Audible start/stop blips and user notifications for failures/no-speech.
final class Cue: NSObject, UNUserNotificationCenterDelegate {
    static let shared = Cue()

    private let center = UNUserNotificationCenter.current()

    private override init() {
        super.init()
        center.delegate = self
    }

    /// Mirrors config.json `sounds` (core-owned); defaults to on.
    var soundsEnabled = true

    func playStartBlip() {
        play(named: "Pop", volume: 0.22)
    }

    func playStopBlip() {
        play(named: "Tink", volume: 0.22)
    }

    func playCycleBlip() {
        play(named: "Tock", volume: 0.18)
    }

    private func play(named name: String, volume: Float) {
        guard soundsEnabled else { return }
        if let sound = NSSound(named: NSSound.Name(name)) {
            sound.volume = volume
            sound.play()
        }
    }

    func requestAuthorizationIfNeeded(_ completion: ((Bool) -> Void)? = nil) {
        center.getNotificationSettings { [weak self] settings in
            guard let self else { return }
            switch settings.authorizationStatus {
            case .notDetermined:
                self.center.requestAuthorization(options: [.alert]) { granted, error in
                    if let error {
                        DebugLog.log("notification authorization error: \(error.localizedDescription)")
                    }
                    DispatchQueue.main.async { completion?(granted) }
                }
            case .authorized, .provisional:
                DispatchQueue.main.async { completion?(true) }
            default:
                DispatchQueue.main.async { completion?(false) }
            }
        }
    }

    func currentAuthorizationStatus(_ completion: @escaping (UNAuthorizationStatus) -> Void) {
        center.getNotificationSettings { settings in
            DispatchQueue.main.async { completion(settings.authorizationStatus) }
        }
    }

    /// Best-effort notification. If notifications are denied, the menu icon and
    /// menu state still surface the error.
    func notify(title: String, body: String) {
        center.getNotificationSettings { [center] settings in
            let status = settings.authorizationStatus
            guard status == .authorized || status == .provisional else {
                DebugLog.log("notification suppressed (authorization=\(status.rawValue)): \(title) — \(body)")
                return
            }
            let content = UNMutableNotificationContent()
            content.title = title
            content.body = body
            let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
            center.add(request) { error in
                if let error {
                    DebugLog.log("notification delivery error: \(error.localizedDescription)")
                }
            }
        }
    }

    // Show banners while TinyTiro is the active (menu-bar) app.
    func userNotificationCenter(_ center: UNUserNotificationCenter,
                                willPresent notification: UNNotification,
                                withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        completionHandler([.banner])
    }
}
