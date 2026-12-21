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

/// The macOS microphone prompt: unanswered until `answer`, then answered for good.
private final class PendingPrompt: @unchecked Sendable {
    private let lock = NSLock()
    private var answered: PermissionValue?
    private var waiting: [CheckedContinuation<PermissionValue, Never>] = []

    var status: PermissionValue {
        lock.withLock { answered ?? .unknown }
    }

    func wait() async -> PermissionValue {
        await withCheckedContinuation { continuation in
            let now = lock.withLock { () -> PermissionValue? in
                if let answered { return answered }
                waiting.append(continuation)
                return nil
            }
            if let now { continuation.resume(returning: now) }
        }
    }

    func answer(_ value: PermissionValue) {
        let resumed = lock.withLock { () -> [CheckedContinuation<PermissionValue, Never>] in
            answered = value
            defer { waiting = [] }
            return waiting
        }
        for c in resumed { c.resume(returning: value) }
    }
}

private final class StreamCounter: @unchecked Sendable {
    private let lock = NSLock()
    private var made = 0

    var count: Int { lock.withLock { made } }

    func make(samples: [Float]) -> DictationStream {
        lock.withLock { made += 1 }
        return FakeDictationStream(samples: samples)
    }
}

private final class HandledFlag: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false
    var isSet: Bool { lock.withLock { value } }
    func set() { lock.withLock { value = true } }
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

    /// Runs an in-person capture session with the microphone on (not muted) and `me.wav` kept,
    /// feeds it one second of voice (while dictating when `dictating`), and returns what the
    /// meeting pipeline got: the `me.wav` samples, the `me` segments, and what the dictation got.
    @available(macOS 14.2, *)
    private func meetingPipelineHears(dictating: Bool) async throws
        -> (wav: Data, segments: Int, dictated: Int, meLevel: Double, muted: Bool)
    {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("khairan-dictation-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let backend = TrackingDictationBackend { _, _ in "Phrase captée par le direct." }
        let models = SpeechModels(backend: backend, forceEnergyVAD: true)
        let capture = DictationOutputCapture()
        let session = CaptureSession(
            config: CaptureSession.Config(vocabulary: [], silenceMs: 400, keepAudio: true, audioDir: dir, room: true, language: "fr"),
            output: capture.output,
            permissions: PermissionsTracker(),
            models: models
        )
        // Pipelines running, no real microphone (the permission is not answered yet).
        session.start(tapSource: .empty, micPermission: .unknown)
        XCTAssertFalse(session.isMicMuted)
        if dictating { session.startDictation() }
        session.feedMicSamplesForTesting(speechSamples(seconds: 1.0))
        let level = session.takeLevelsForTesting().me
        let dictated = dictating ? session.finishDictation().count : 0
        // Trailing silence closes the utterance, as after someone stops talking.
        session.feedMicSamplesForTesting([Float](repeating: 0, count: AudioFormat.sampleRateInt))
        await session.stop()
        let segments = capture.all().filter { ($0["type"] as? String) == "segment" && ($0["channel"] as? String) == "me" }.count
        let wav = try Data(contentsOf: dir.appendingPathComponent("me.wav"))
        return (wav, segments, dictated, level, session.isMicMuted)
    }

    @available(macOS 14.2, *)
    func testCaptureSessionDictationSilencesMeWithoutAlteringMuteAndMeasuresRawLevel() async throws {
        // Without a dictation, the meeting hears the voice: the check below is not vacuous.
        let control = try await meetingPipelineHears(dictating: false)
        XCTAssertGreaterThan(control.wav.count, 44 + AudioFormat.sampleRateInt)
        XCTAssertTrue(control.wav.dropFirst(44).contains { $0 != 0 }, "the unmuted microphone reaches me.wav")

        let dictation = try await meetingPipelineHears(dictating: true)
        XCTAssertEqual(dictation.dictated, AudioFormat.sampleRateInt, "the dictation gets the raw voice")
        XCTAssertGreaterThan(dictation.meLevel, -25.0, "VU meter must still see the raw dictation voice")
        XCTAssertGreaterThan(dictation.wav.count, 44 + AudioFormat.sampleRateInt, "me.wav and its clock go on")
        XCTAssertTrue(dictation.wav.dropFirst(44).allSatisfy { $0 == 0 }, "me.wav must not hear the dictated words")
        // Live transcription timing varies (the recognizer loads in the background): me.wav above is
        // the exact record of what the meeting pipeline received; no segment may come of it either.
        XCTAssertEqual(dictation.segments, 0, "dictated audio must not produce live meeting segments")
        XCTAssertFalse(dictation.muted, "dictation must never flip micMuted")
    }

    /// A first dictation waits for the macOS microphone prompt without holding up the command
    /// loop: a cancel sent meanwhile is handled, and the late answer records nothing.
    func testMicrophonePromptDoesNotBlockTheCommandLoop() async {
        let backend = TrackingDictationBackend { _, _ in "Après la réponse." }
        let capture = DictationOutputCapture()
        let prompt = PendingPrompt()
        let streams = StreamCounter()
        let controller = Controller(
            output: capture.output,
            backend: backend,
            microphone: MicrophoneAuthorization(status: { prompt.status }, request: { await prompt.wait() }),
            makeDictationStream: { _, _ in streams.make(samples: speechSamples(seconds: 1.0)) },
            dictationIdleDelay: 10
        )
        let handled = HandledFlag()
        Task {
            await controller.handle(.dictateStart(id: "d-prompt", language: "fr", vocabulary: []))
            handled.set()
        }
        let returned = await capture.wait(timeout: 2) { handled.isSet }
        XCTAssertTrue(returned, "dictate_start must not wait for the microphone prompt")
        await controller.handle(.dictateCancel(id: "d-prompt"))
        prompt.answer(.granted)
        try? await Task.sleep(nanoseconds: 200_000_000)
        XCTAssertEqual(streams.count, 0, "a dictation cancelled during the prompt never opens the microphone")
        XCTAssertFalse(capture.all().contains { ($0["type"] as? String) == "dictation" && ($0["id"] as? String) == "d-prompt" })

        // Once answered, the next dictation records at once.
        await controller.handle(.dictateStart(id: "d-next", language: "fr", vocabulary: []))
        await controller.handle(.dictateStop(id: "d-next"))
        let done = await capture.wait {
            capture.all().contains { ($0["type"] as? String) == "dictation_done" && ($0["id"] as? String) == "d-next" }
        }
        XCTAssertTrue(done)
        XCTAssertEqual(streams.count, 1)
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
