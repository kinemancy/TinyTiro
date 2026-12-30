import Carbon
import CoreGraphics
import Foundation

/// Global Carbon hotkey (Option+Space dictation and Option+Shift+Space language
/// cycle in TinyTiro). Carbon hotkeys are layout-independent and need no Input
/// Monitoring permission, but they do require a bundled app and fail if another
/// app already owns the chord.
///
/// Because TinyTiro registers more than one chord, each instance filters
/// `kEventHotKeyPressed` events by its own signature and id. Carbon handlers on
/// the same target form a chain that stops at the first handler returning
/// `noErr`, so a handler that does not own the event must return
/// `eventNotHandledErr` to let the next chord's handler see it.
final class HotKey {
    private let signature: OSType
    private let hotKeyID: UInt32
    private let debounceInterval: CFTimeInterval
    private var hotKeyRef: EventHotKeyRef?
    private var eventHandlerRef: EventHandlerRef?
    private var onPress: (() -> Void)?
    private var lastTrigger: CFTimeInterval = 0
    private var trackedKeyCode: CGKeyCode = 49
    private var releaseTimer: Timer?

    private(set) var isRegistered = false

    init(signature: OSType = 0x44494354, id: UInt32 = 1, debounceInterval: CFTimeInterval = 0.25) {
        self.signature = signature
        self.hotKeyID = id
        self.debounceInterval = debounceInterval
    }

    func register(keyCode: UInt32 = 49, modifiers: UInt32 = UInt32(optionKey), onPress handler: @escaping () -> Void) -> OSStatus {
        unregister()
        self.onPress = handler
        self.trackedKeyCode = CGKeyCode(keyCode)

        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        let selfPtr = Unmanaged.passUnretained(self).toOpaque()
        let installStatus = InstallEventHandler(
            GetApplicationEventTarget(),
            { _, eventRef, userData -> OSStatus in
                guard let userData, let eventRef else { return OSStatus(eventNotHandledErr) }
                let hotKey = Unmanaged<HotKey>.fromOpaque(userData).takeUnretainedValue()
                var eventID = EventHotKeyID(signature: 0, id: 0)
                let err = GetEventParameter(
                    eventRef,
                    EventParamName(kEventParamDirectObject),
                    EventParamType(typeEventHotKeyID),
                    nil,
                    MemoryLayout<EventHotKeyID>.size,
                    nil,
                    &eventID
                )
                guard err == noErr, eventID.signature == hotKey.signature, eventID.id == hotKey.hotKeyID else {
                    // Not our chord: keep the Carbon handler chain going so the
                    // other HotKey instance on this target can receive it.
                    return OSStatus(eventNotHandledErr)
                }
                hotKey.handleEvent()
                return noErr
            },
            1,
            &eventType,
            selfPtr,
            &eventHandlerRef
        )
        guard installStatus == noErr else {
            eventHandlerRef = nil
            onPress = nil
            return installStatus
        }

        let carbonID = EventHotKeyID(signature: signature, id: self.hotKeyID)
        let status = RegisterEventHotKey(
            keyCode,
            modifiers,
            carbonID,
            GetApplicationEventTarget(),
            0,
            &hotKeyRef
        )
        guard status == noErr else {
            if let handler = eventHandlerRef {
                RemoveEventHandler(handler)
                eventHandlerRef = nil
            }
            hotKeyRef = nil
            onPress = nil
            return status
        }
        isRegistered = true
        return noErr
    }

    func unregister() {
        if let ref = hotKeyRef {
            UnregisterEventHotKey(ref)
            hotKeyRef = nil
        }
        if let handler = eventHandlerRef {
            RemoveEventHandler(handler)
            eventHandlerRef = nil
        }
        releaseTimer?.invalidate()
        releaseTimer = nil
        isRegistered = false
        onPress = nil
    }

    private func handleEvent() {
        let now = CFAbsoluteTimeGetCurrent()
        // Carbon can fire repeatedly while the chord is held (key auto-repeat).
        // Ignore repeats until the physical key has been released, and also
        // debounce very fast duplicate events.
        if releaseTimer != nil || now - lastTrigger < debounceInterval {
            return
        }
        lastTrigger = now
        onPress?()
        watchForRelease()
    }

    private func watchForRelease() {
        guard isKeyDown() else { return }
        let timer = Timer(timeInterval: 0.05, repeats: true) { [weak self] timer in
            guard let self else {
                timer.invalidate()
                return
            }
            if !self.isKeyDown() {
                timer.invalidate()
                if self.releaseTimer === timer {
                    self.releaseTimer = nil
                }
            }
        }
        releaseTimer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    private func isKeyDown() -> Bool {
        CGEventSource.keyState(.combinedSessionState, key: trackedKeyCode)
    }

    deinit {
        unregister()
    }
}
