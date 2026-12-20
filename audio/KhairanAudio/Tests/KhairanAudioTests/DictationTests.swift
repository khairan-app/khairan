import Foundation
import XCTest
@testable import KhairanAudioKit

private final class FakeDictationStream: DictationStream, @unchecked Sendable {
    private let lock = NSLock()
    private var samples: [Float]
    private(set) var stopped = false
    private(set) var cancelled = false

    init(samples: [Float]) {
        self.samples = samples
    }

    func stop() -> [Float] {
        lock.lock(); defer { lock.unlock() }
        stopped = true
        return samples
    }

    func cancel() {
        lock.lock(); defer { lock.unlock() }
        cancelled = true
        samples = []
    }
}

private final class RecordingRecognizer: SpeechRecognizer, @unchecked Sendable {
    let name = "fake-dictation"
    private let lock = NSLock()
    private var _calls: [(sampleCount: Int, language: String?)] = []
    private let respond: (Int, String?) -> String

    init(respond: @escaping (Int, String?) -> String) {
        self.respond = respond
    }

    var calls: [(sampleCount: Int, language: String?)] {
        lock.lock(); defer { lock.unlock() }
        return _calls
    }

    func transcribe(_ samples: [Float]) async throws -> String {
        try await transcribeDetailed(samples, language: nil).text
    }

    func transcribeDetailed(_ samples: [Float], language: String?) async throws -> (text: String, confidence: Float?) {
        let idx = lock.withLock { () -> Int in
            let current = _calls.count
            _calls.append((samples.count, language))
            return current
        }
        return (respond(idx, language), 0.95)
    }
}

private final class TrackingDictationBackend: SpeechBackend, @unchecked Sendable {
    let asrName = "fake-dictation"
    private let lock = NSLock()
    private weak var last: RecordingRecognizer?
    private let respond: (Int, String?) -> String
    private(set) var loads = 0

    init(respond: @escaping (Int, String?) -> String) {
        self.respond = respond
    }

    var recognizerAlive: Bool {
        lock.lock(); defer { lock.unlock() }
        return last != nil
    }

    var lastRecognizer: RecordingRecognizer? {
        lock.lock(); defer { lock.unlock() }
        return last
    }

    func loadRecognizer() async throws -> SpeechRecognizer {
        let r = RecordingRecognizer(respond: respond)
        lock.withLock {
            loads += 1
            last = r
        }
        return r
    }

    func loadVADFactory() async throws -> () -> VoiceActivityDetector {
        { EnergyVAD() }
    }

    func loadDiarizer() async throws -> SpeakerDiarizer {
        throw SpeechModelError.unavailable("unused")
    }
}

private final class DictationOutputCapture: @unchecked Sendable {
    private let lock = NSLock()
    private var messages: [[String: Any]] = []

    lazy var output = Output(writer: { [weak self] data in
        if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            self?.lock.lock()
            self?.messages.append(obj)
            self?.lock.unlock()
        }
        return true
    })

    func all() -> [[String: Any]] {
        lock.lock(); defer { lock.unlock() }
        return messages
    }

    func wait(timeout: TimeInterval = 5, until predicate: () -> Bool) async -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if predicate() { return true }
            try? await Task.sleep(nanoseconds: 20_000_000)
        }
        return predicate()
    }
}

/// Generates a 440 Hz tone at -12 dBFS (well above EnergyVAD's threshold).
private func speechSamples(seconds: Double) -> [Float] {
    let count = Int(seconds * AudioFormat.sampleRate)
    let amplitude: Float = 0.25
    return (0..<count).map { i in
        amplitude * sin(Float(i) * 2 * .pi * 440 / Float(AudioFormat.sampleRate))
    }
}

final class DictationTests: XCTestCase {
    func testStandaloneDictationRoundTripWithVocabularyAndWarmUnload() async {
        let backend = TrackingDictationBackend { _, _ in "Relire le devis andromede demain matin." }
        let capture = DictationOutputCapture()
        let stream = FakeDictationStream(samples: speechSamples(seconds: 1.5))
        let granted = MicrophoneAuthorization(status: { .granted }, request: { .granted })
        let controller = Controller(
            output: capture.output,
            backend: backend,
            microphone: granted,
            makeDictationStream: { _, _ in stream },
            dictationIdleDelay: 0.25
        )

        await controller.handle(.dictateStart(id: "d-1", language: "fr", vocabulary: ["Andromède"]))
        let recorded = await capture.wait {
            capture.all().contains { ($0["type"] as? String) == "dictation" && ($0["state"] as? String) == "recording" }
        }
        XCTAssertTrue(recorded)

        // A second dictation while one is active is refused with `dictate_failed`.
        await controller.handle(.dictateStart(id: "d-2", language: "fr", vocabulary: []))
        let refused = await capture.wait {
            capture.all().contains { ($0["type"] as? String) == "error" && ($0["code"] as? String) == "dictate_failed" }
        }
        XCTAssertTrue(refused)

        await controller.handle(.dictateStop(id: "d-1"))
        let done = await capture.wait {
            capture.all().contains { ($0["type"] as? String) == "dictation_done" && ($0["id"] as? String) == "d-1" }
        }
        XCTAssertTrue(done)
        XCTAssertTrue(stream.stopped)

        let msg = capture.all().first { ($0["type"] as? String) == "dictation_done" }
        XCTAssertEqual(msg?["text"] as? String, "Relire le devis Andromède demain matin.")
        XCTAssertEqual(backend.lastRecognizer?.calls.first?.language, "fr")

        // Recognizer stays warm briefly, then unloads after `dictationIdleDelay`.
        let freed = await capture.wait(timeout: 5) { !backend.recognizerAlive }
        XCTAssertTrue(freed, "recognizer should unload after the dictation idle delay")
    }

    func testDictationCancelEmitsNoDoneAndAllowsNextDictation() async {
        let backend = TrackingDictationBackend { _, _ in "Ne doit pas apparaître." }
        let capture = DictationOutputCapture()
        var created: [FakeDictationStream] = []
        let granted = MicrophoneAuthorization(status: { .granted }, request: { .granted })
        let controller = Controller(
            output: capture.output,
            backend: backend,
            microphone: granted,
            makeDictationStream: { _, _ in
                let s = FakeDictationStream(samples: speechSamples(seconds: 1.0))
                created.append(s)
                return s
            },
            dictationIdleDelay: 10
        )

        await controller.handle(.dictateStart(id: "d-cancel", language: "fr", vocabulary: []))
        await controller.handle(.dictateCancel(id: "d-cancel"))
        XCTAssertTrue(created.first?.cancelled == true)

        // Another dictation can start right away.
        await controller.handle(.dictateStart(id: "d-next", language: "fr", vocabulary: []))
        await controller.handle(.dictateStop(id: "d-next"))
        let done = await capture.wait {
            capture.all().contains { ($0["type"] as? String) == "dictation_done" && ($0["id"] as? String) == "d-next" }
        }
        XCTAssertTrue(done)
        XCTAssertFalse(capture.all().contains { ($0["type"] as? String) == "dictation_done" && ($0["id"] as? String) == "d-cancel" })
    }

    func testLongDictationIsChunkedIntoBoundedUtterances() async throws {
        let backend = TrackingDictationBackend { idx, _ in "Partie \(idx + 1)." }
        let models = SpeechModels(backend: backend, forceEnergyVAD: true)
        // 60 seconds of continuous speech must be cut by UtteranceSegmenter (max 25 s per chunk).
        let samples = speechSamples(seconds: 60)
        let text = try await DictationTranscriber.transcribe(
            samples: samples,
            language: "fr",
            vocabulary: [],
            models: models
        )
        let calls = try XCTUnwrap(backend.lastRecognizer?.calls)
        XCTAssertGreaterThanOrEqual(calls.count, 3, "60 s of continuous speech must be split into >= 3 chunks")
        for call in calls {
            XCTAssertLessThanOrEqual(call.sampleCount, 26 * AudioFormat.sampleRateInt)
        }
        XCTAssertEqual(text, "Partie 1. Partie 2. Partie 3.")
    }

    func testCaptureSessionDictationSilencesMeWithoutAlteringMuteAndMeasuresRawLevel() async {
        let backend = TrackingDictationBackend { _, _ in "Phrase captée par le direct." }
        let models = SpeechModels(backend: backend, forceEnergyVAD: true)
        let capture = DictationOutputCapture()
        let session = CaptureSession(
            config: CaptureSession.Config(vocabulary: [], silenceMs: 400, keepAudio: false, audioDir: nil, room: true, language: "fr"),
            output: capture.output,
            permissions: PermissionsTracker(),
            models: models
        )
        session.setMicMuted(true)
        session.startDictation()
        let speech = speechSamples(seconds: 1.0)
        session.feedMicSamplesForTesting(speech)

        // Raw `me` level must reflect the speaker's voice while dictating (not silence).
        let levels = session.takeLevelsForTesting()
        XCTAssertGreaterThan(levels.me, -25.0, "VU meter must still see the raw dictation voice")

        let collected = session.finishDictation()
        XCTAssertEqual(collected.count, speech.count)
        // Dictation must never flip `micMuted`.
        XCTAssertTrue(session.isMicMuted)

        // Wait briefly and verify no live `segment` was emitted for `me`.
        await session.stop()
        let segments = capture.all().filter { ($0["type"] as? String) == "segment" }
        XCTAssertTrue(segments.isEmpty, "dictated audio must not produce live meeting segments")
    }

    func testFeedbackToneForDictateIsDistinctAndNonEmpty() {
        let detect = FeedbackTone.samples(for: .detect)
        let dictate = FeedbackTone.samples(for: .dictate)
        XCTAssertFalse(dictate.isEmpty)
        XCTAssertNotEqual(detect, dictate)
    }

    func testMeetingStopDuringActiveDictationHandsOffTranscription() async {
        let backend = TrackingDictationBackend { _, _ in "Note dictée juste avant arrêt." }
        let capture = DictationOutputCapture()
        // Denied mic avoids touching hardware during `start` while still creating a `CaptureSession`.
        let denied = MicrophoneAuthorization(status: { .denied }, request: { .denied })
        let controller = Controller(
            output: capture.output,
            backend: backend,
            microphone: denied,
            dictationIdleDelay: 0.2
        )

        var opts = StartOptions()
        opts.room = true
        opts.language = "fr"
        await controller.handle(.start(opts))
        await controller.handle(.dictateStart(id: "d-stop", language: nil, vocabulary: []))
        let recording = await capture.wait {
            capture.all().contains { ($0["type"] as? String) == "dictation" && ($0["id"] as? String) == "d-stop" && ($0["state"] as? String) == "recording" }
        }
        XCTAssertTrue(recording)

        // Stopping the meeting must automatically hand off the active dictation before stopping.
        await controller.handle(.stop)
        let transcribingAndDone = await capture.wait {
            capture.all().contains { ($0["type"] as? String) == "dictation" && ($0["id"] as? String) == "d-stop" && ($0["state"] as? String) == "transcribing" }
                && capture.all().contains { ($0["type"] as? String) == "dictation_done" && ($0["id"] as? String) == "d-stop" }
                && capture.all().contains { ($0["type"] as? String) == "state" && ($0["state"] as? String) == "stopped" }
        }
        XCTAssertTrue(transcribingAndDone)
    }
}
