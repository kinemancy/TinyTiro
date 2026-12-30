import Foundation

enum TranscriptionResult {
    case success(String)
    case noSpeech
    case failure(String)
}

/// Thin wrapper over tinytiro-core's C ABI. The core owns the warm tinyasr
/// session, one-pack-at-a-time swapping, transcript joining and error strings;
/// Swift serialises calls on one high-QoS queue so dictation ignores busy state.
final class TranscriptionService {
    private let queue = DispatchQueue(label: "com.kinemancy.tinytiro.transcription", qos: .userInitiated)
    private let callbackQueue: DispatchQueue
    private let core: CoreBridge
    private var desiredLanguage: String

    /// Called on the callback queue when an idle language swap fails to load.
    var onSetupError: ((String) -> Void)?

    init(core: CoreBridge,
         language: String,
         callbackQueue: DispatchQueue = .main) {
        self.core = core
        self.desiredLanguage = language
        self.callbackQueue = callbackQueue
        DebugLog.log("transcription service initialized (core=\(core.isValid))")
    }

    /// Updates the active language. If a pack is already warm, the core frees
    /// the old pack and loads the selected one on the serial queue; if nothing
    /// is loaded yet it stays lazy until the first dictation.
    func setLanguage(_ language: String, completion: ((String?) -> Void)? = nil) {
        queue.async { [weak self] in
            guard let self else { return }
            self.desiredLanguage = language
            let message = self.core.prepareLanguage(language)
            if let completion {
                self.callbackQueue.async { completion(message) }
            } else if let message {
                self.callbackQueue.async { self.onSetupError?(message) }
            }
        }
    }

    /// Transcribes one utterance. `samples` are 16 kHz mono float32.
    /// Completion is delivered on `callbackQueue`; success carries exact text.
    func transcribe(samples: [Float], language: String, completion: @escaping (TranscriptionResult) -> Void) {
        queue.async { [weak self] in
            guard let self else { return }
            let started = monotonicMilliseconds()
            let result: TranscriptionResult
            if let response = self.core.transcribe(samples: samples, lang: language),
               let status = response["status"] as? String {
                switch status {
                case "ok":
                    let text = response["text"] as? String ?? ""
                    if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        result = .noSpeech
                    } else {
                        result = .success(text)
                        let elapsed = monotonicMilliseconds() - started
                        let audioSeconds = Double(samples.count) / 16_000.0
                        DebugLog.log(String(
                            format: "utterance done: lang=%@ audio=%.2fs chars=%d (%.0fms)",
                            language, audioSeconds, text.count, elapsed
                        ))
                    }
                case "nospeech":
                    result = .noSpeech
                case "error":
                    let message = response["error"] as? String ?? "Transcription failed"
                    DebugLog.log("utterance failed: \(message)")
                    result = .failure(message)
                default:
                    result = .failure("Transcription failed: unexpected core response")
                }
            } else {
                result = .failure("Transcription failed: core returned no response")
            }
            self.callbackQueue.async { completion(result) }
        }
    }

    /// Waits until queued transcription calls have finished (app quit). The
    /// engine itself is owned/freed by CoreBridge.
    func shutdown() {
        queue.sync {}
    }
}
