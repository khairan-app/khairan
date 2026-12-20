// In-memory voice dictation (`dictate_start` / `dictate_stop` / `dictate_cancel`).
//
// Dictated audio never touches disk: samples are accumulated in memory (capped at 10 minutes),
// segmented into <= 25 s utterances by `UtteranceSegmenter` (so long dictations stay within
// the live ASR model's window), transcribed with the live recognizer + language hint +
// vocabulary correction + hallucination filtering, and joined into a single string.

import Foundation

enum DictationLimits {
    /// Hard safety cap for a single dictation (10 minutes at 16 kHz ≈ 38 MB of Float32).
    static let maxSeconds = 600
    static let maxSamples = maxSeconds * AudioFormat.sampleRateInt
    /// How long the live recognizer stays warm after a dictation outside a capture (5 minutes).
    static let idleUnloadSeconds: TimeInterval = 300
}

enum DictationError: Error, Equatable, CustomStringConvertible {
    case modelUnavailable
    case cancelled

    var description: String {
        switch self {
        case .modelUnavailable:
            return "Modèle de transcription indisponible."
        case .cancelled:
            return "Dictée annulée."
        }
    }
}

/// Thread-safe accumulator of 16 kHz mono samples with a hard upper bound so dictation memory
/// never grows unbounded.
final class BoundedSampleBuffer: @unchecked Sendable {
    let maxSamples: Int
    private let lock = NSLock()
    private var storage: [Float] = []

    init(maxSamples: Int = DictationLimits.maxSamples) {
        self.maxSamples = max(0, maxSamples)
    }

    func append(_ samples: [Float]) {
        guard !samples.isEmpty else { return }
        lock.lock()
        let remaining = maxSamples - storage.count
        if remaining > 0 {
            if samples.count <= remaining {
                storage.append(contentsOf: samples)
            } else {
                storage.append(contentsOf: samples.prefix(remaining))
            }
        }
        lock.unlock()
    }

    var samples: [Float] {
        lock.lock()
        defer { lock.unlock() }
        return storage
    }

    func clear() {
        lock.lock()
        storage.removeAll(keepingCapacity: false)
        lock.unlock()
    }
}

/// Microphone capture for a dictation outside a meeting. Replaced in tests so controller tests
/// never touch audio hardware.
protocol DictationStream: AnyObject, Sendable {
    /// Stops recording and returns the collected 16 kHz mono samples.
    func stop() -> [Float]
    /// Stops recording and discards any collected samples.
    func cancel()
}

/// Live microphone stream for a dictation outside a meeting: captures with `voiceProcessing:
/// false` (no call audio to cancel), resamples to 16 kHz mono into a `BoundedSampleBuffer`, and
/// publishes `level { me, them: -100 }` every 250 ms while recording.
@available(macOS 14.2, *)
final class LiveDictationStream: DictationStream, @unchecked Sendable {
    private let lock = NSLock()
    private let buffer: BoundedSampleBuffer
    private let resampler = Resampler()
    private let meter = LevelMeter()
    private let levels: LevelEmitter
    private var mic: MicCapture?
    private var stopped = false

    init(inputDevice: String?, output: Output, maxSamples: Int = DictationLimits.maxSamples) throws {
        self.buffer = BoundedSampleBuffer(maxSamples: maxSamples)
        self.levels = LevelEmitter(meter: meter, output: output)
        let mic = MicCapture(voiceProcessing: false, inputDevice: inputDevice) { [weak self] samples, rate in
            self?.handleSamples(samples, sampleRate: rate)
        }
        try mic.start()
        self.mic = mic
        self.levels.start()
    }

    private func handleSamples(_ samples: [Float], sampleRate: Double) {
        let out = resampler.process(samples, sampleRate: sampleRate)
        guard !out.isEmpty else { return }
        meter.add(out, channel: .me)
        buffer.append(out)
    }

    func stop() -> [Float] {
        teardown()
        return buffer.samples
    }

    func cancel() {
        teardown()
        buffer.clear()
    }

    private func teardown() {
        lock.lock()
        if stopped {
            lock.unlock()
            return
        }
        stopped = true
        let activeMic = mic
        mic = nil
        lock.unlock()
        activeMic?.stop()
        levels.stop()
    }
}

/// Segments an in-memory dictation buffer into <= 25 s utterances and transcribes each one with
/// the live recognizer, applying letter normalization, vocabulary correction, and hallucination
/// filtering.
enum DictationTranscriber {
    static func transcribe(samples: [Float],
                           language: String?,
                           vocabulary: [String],
                           models: SpeechModels,
                           cancel: CancelFlag = CancelFlag(),
                           config: SegmenterConfig = SegmenterConfig()) async throws -> String {
        guard !samples.isEmpty else { return "" }
        if cancel.isCancelled { throw DictationError.cancelled }

        guard let recognizer = await models.recognizer() else {
            throw DictationError.modelUnavailable
        }
        let vad = await models.makeVAD()
        let corrector = VocabularyCorrector(vocabulary: vocabulary)

        var segmenter = UtteranceSegmenter(config: config)
        let frameSize = max(1, vad.frameSize)
        var parts: [String] = []

        func handle(_ utterance: Utterance) async throws {
            if cancel.isCancelled { throw DictationError.cancelled }
            let (raw, confidence) = try await recognizer.transcribeDetailed(utterance.samples, language: language)
            let cleaned = corrector.correct(
                SpelledLetters.normalize(raw.trimmingCharacters(in: .whitespacesAndNewlines), language: language)
            )
            guard !cleaned.isEmpty else { return }
            if let why = HallucinationFilter.rejection(
                text: cleaned, confidence: confidence, duration: utterance.duration,
                rmsDb: HallucinationFilter.rmsDb(utterance.samples)
            ) {
                Log.info("dictation: sentence dropped (\(cleaned.count) chars, \(String(format: "%.1f", utterance.duration)) s): \(why)")
                return
            }
            parts.append(cleaned)
        }

        var offset = 0
        while samples.count - offset >= frameSize {
            if cancel.isCancelled { throw DictationError.cancelled }
            let frame = Array(samples[offset..<(offset + frameSize)])
            offset += frameSize
            let p = (try? await vad.speechProbability(frame)) ?? 0
            for utterance in segmenter.push(frame, probability: p) {
                try await handle(utterance)
            }
        }
        if offset < samples.count {
            if cancel.isCancelled { throw DictationError.cancelled }
            var last = Array(samples[offset..<samples.count])
            last += [Float](repeating: 0, count: frameSize - last.count)
            let p = (try? await vad.speechProbability(last)) ?? 0
            for utterance in segmenter.push(last, probability: p) {
                try await handle(utterance)
            }
        }
        if let utterance = segmenter.flush() {
            try await handle(utterance)
        }

        if cancel.isCancelled { throw DictationError.cancelled }
        return parts.joined(separator: " ")
    }
}
