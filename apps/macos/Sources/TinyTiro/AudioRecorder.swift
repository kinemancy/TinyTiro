import AVFoundation
import Foundation

enum AudioRecorderError: LocalizedError {
    case noInput
    case converterFailed
    case startFailed(String)

    var errorDescription: String? {
        switch self {
        case .noInput:
            return "No microphone found, or it is unavailable."
        case .converterFailed:
            return "Could not convert microphone audio to 16 kHz mono."
        case .startFailed(let reason):
            return "Could not start microphone capture: \(reason)"
        }
    }
}

/// Captures the current default input with AVAudioEngine and converts it to
/// 16 kHz mono float32 samples kept in memory (3.8 MB per minute).
final class AudioRecorder: NSObject {
    private var engine: AVAudioEngine?
    private var converter: AVAudioConverter?
    private var configObserver: NSObjectProtocol?
    private var running = false

    private let sampleLock = NSLock()
    private var samples: [Float] = []
    private var peak: Float = 0

    private let targetFormat = AVAudioFormat(
        commonFormat: .pcmFormatFloat32,
        sampleRate: 16_000,
        channels: 1,
        interleaved: false
    )!

    /// Called on the main queue when the audio route changes mid-recording.
    var onConfigurationChange: (() -> Void)?

    private(set) var inputDescription = ""

    static func authorizationStatus() -> AVAuthorizationStatus {
        AVCaptureDevice.authorizationStatus(for: .audio)
    }

    static func requestPermission(_ completion: @escaping (Bool) -> Void) {
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized:
            DispatchQueue.main.async { completion(true) }
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .audio) { granted in
                DispatchQueue.main.async { completion(granted) }
            }
        default:
            DispatchQueue.main.async { completion(false) }
        }
    }

    /// Recreates the engine for every utterance so the format follows the
    /// current default input at record time (webcam, AirPods, headset, ...).
    func start() throws {
        guard !running, engine == nil else { return }

        let engine = AVAudioEngine()
        let input = engine.inputNode
        let inputFormat = input.outputFormat(forBus: 0)
        guard inputFormat.sampleRate > 0, inputFormat.channelCount > 0 else {
            throw AudioRecorderError.noInput
        }
        guard let converter = AVAudioConverter(from: inputFormat, to: targetFormat) else {
            throw AudioRecorderError.converterFailed
        }

        sampleLock.lock()
        samples.removeAll(keepingCapacity: false)
        peak = 0
        sampleLock.unlock()

        self.engine = engine
        self.converter = converter
        inputDescription = String(format: "%.0f Hz, %u ch", inputFormat.sampleRate, inputFormat.channelCount)

        input.installTap(onBus: 0, bufferSize: 2048, format: inputFormat) { [weak self] buffer, _ in
            self?.process(buffer)
        }

        configObserver = NotificationCenter.default.addObserver(
            forName: .AVAudioEngineConfigurationChange,
            object: engine,
            queue: .main
        ) { [weak self] _ in
            guard let self, self.running else { return }
            DebugLog.log("audio configuration change while recording (\(self.inputDescription))")
            self.onConfigurationChange?()
        }

        engine.prepare()
        do {
            try engine.start()
        } catch {
            input.removeTap(onBus: 0)
            removeObserver()
            self.engine = nil
            self.converter = nil
            throw AudioRecorderError.startFailed(error.localizedDescription)
        }
        running = true
        DebugLog.log("recording started from \(inputDescription)")
    }

    /// Stops capture and returns all 16 kHz mono float32 samples collected.
    func stop() -> [Float] {
        guard running else { return [] }
        running = false
        removeObserver()
        if let engine {
            engine.inputNode.removeTap(onBus: 0)
            engine.stop()
        }
        engine = nil
        converter = nil

        sampleLock.lock()
        let out = samples
        let pk = peak
        samples.removeAll(keepingCapacity: false)
        sampleLock.unlock()
        DebugLog.log("recording stopped: \(out.count) samples (\(Double(out.count) / 16_000.0) s), peak \(String(format: "%.3f", pk))")
        return out
    }

    /// Stops capture and discards buffered audio.
    func cancel() {
        _ = stop()
    }

    private func removeObserver() {
        if let obs = configObserver {
            NotificationCenter.default.removeObserver(obs)
            configObserver = nil
        }
    }

    private func process(_ buffer: AVAudioPCMBuffer) {
        guard let converter else { return }
        let ratio = targetFormat.sampleRate / buffer.format.sampleRate
        let capacity = AVAudioFrameCount(Double(buffer.frameLength) * ratio) + 128
        guard let output = AVAudioPCMBuffer(pcmFormat: targetFormat, frameCapacity: capacity) else { return }

        var supplied = false
        var error: NSError?
        let status = converter.convert(to: output, error: &error) { _, statusPointer in
            if supplied {
                statusPointer.pointee = .noDataNow
                return nil
            }
            supplied = true
            statusPointer.pointee = .haveData
            return buffer
        }
        guard status != .error, output.frameLength > 0, let channel = output.floatChannelData?[0] else { return }

        let count = Int(output.frameLength)
        let chunk = Array(UnsafeBufferPointer(start: channel, count: count))
        sampleLock.lock()
        samples.append(contentsOf: chunk)
        for v in chunk where abs(v) > peak { peak = abs(v) }
        sampleLock.unlock()
    }
}
