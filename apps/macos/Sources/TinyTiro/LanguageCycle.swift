import Foundation

/// Pure cycling logic for the language shortcut. Operates on exact language
/// codes from the active list (never enum cases). Requests while recording or
/// transcribing are ignored so the current utterance's language stays
/// unambiguous. One active language is a no-op.
struct LanguageCycler {
    private(set) var order: [String]
    private(set) var current: String
    private(set) var transitions = 0

    init(order: [String] = ["en"], language: String = "en") {
        let clean = order.isEmpty ? [language] : order
        self.order = clean
        self.current = clean.contains(language) ? language : clean[0]
    }

    static func next(after language: String, in order: [String]) -> String {
        guard !order.isEmpty else { return language }
        guard let index = order.firstIndex(of: language) else { return order[0] }
        return order[(index + 1) % order.count]
    }

    mutating func setOrder(_ newOrder: [String], current: String? = nil) {
        guard !newOrder.isEmpty else { return }
        order = newOrder
        if let current, newOrder.contains(current) {
            self.current = current
        } else if !newOrder.contains(self.current) {
            self.current = newOrder[0]
        }
    }

    /// Keeps the cycle position in sync when the language is changed from the
    /// menu or core state changes.
    mutating func sync(to language: String) {
        if order.contains(language) {
            current = language
        }
    }

    /// Returns the newly selected code, or nil when ignored (busy or N == 1).
    mutating func requestCycle(isBusy: Bool) -> String? {
        guard !isBusy else { return nil }
        guard order.count > 1 else { return nil }
        current = Self.next(after: current, in: order)
        transitions += 1
        return current
    }
}

/// Coalesces rapid cycle presses into one model-sync request. Each call replaces
/// the pending work item, so only the final language after a burst reaches
/// `sink`; intermediate packs are never loaded. All state is used from the
/// debouncer's queue (`.main` in the app).
final class LanguageSyncDebouncer {
    private let delay: TimeInterval
    private let queue: DispatchQueue
    private let sink: (String) -> Void
    private var pending: DispatchWorkItem?
    private var generation = 0

    private(set) var requests = 0
    private(set) var deliveries = 0

    init(delay: TimeInterval = 0.25,
         queue: DispatchQueue = .main,
         sink: @escaping (String) -> Void) {
        self.delay = delay
        self.queue = queue
        self.sink = sink
    }

    func request(_ language: String) {
        requests += 1
        generation += 1
        let expected = generation
        pending?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self, self.generation == expected else { return }
            self.pending = nil
            self.deliveries += 1
            self.sink(language)
        }
        pending = work
        queue.asyncAfter(deadline: .now() + delay, execute: work)
    }

    /// Immediately delivers a language change (menu selection), discarding any
    /// pending coalesced request for an older target.
    func deliverNow(_ language: String) {
        generation += 1
        pending?.cancel()
        pending = nil
        deliveries += 1
        sink(language)
    }

    func cancel() {
        generation += 1
        pending?.cancel()
        pending = nil
    }
}
