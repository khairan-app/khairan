import AVFoundation
import Foundation
import XCTest
@testable import KhairanAudioKit

/// Two voices, "b" first: their labels are S1 and S2. Counts how often the vectors are asked for.
private final class VoicedDiarizer: SpeakerDiarizer {
    var voicesAsked = 0
    let raw = [RawSpeakerTurn(speakerId: "b", start: 1, end: 4), RawSpeakerTurn(speakerId: "a", start: 4.5, end: 6),
               RawSpeakerTurn(speakerId: "b", start: 6, end: 7.5)]

    func diarize(fileURL: URL) async throws -> [RawSpeakerTurn] { raw }

    func diarizeWithVoices(fileURL: URL) async throws -> (turns: [RawSpeakerTurn], voices: [String: [Float]]) {
        voicesAsked += 1
        return (raw, ["a": [0, 5], "b": [3, 4]])
    }
}

private final class VoicedBackend: SpeechBackend {
    let asrName = "fake"
    let diarizer = VoicedDiarizer()
    func loadRecognizer() async throws -> SpeechRecognizer { throw SpeechModelError.unavailable("unused") }
    func loadVADFactory() async throws -> () -> VoiceActivityDetector { throw SpeechModelError.unavailable("unused") }
    func loadDiarizer() async throws -> SpeakerDiarizer { diarizer }
}

final class VoiceprintTests: XCTestCase {
    private let diarizer = VoicedDiarizer()

    func testVoiceprintsFollowTheRenamingOfTheTurns() {
        let out = DiarizationMapper.voiceprints(from: diarizer.raw, voices: ["a": [0, 5], "b": [3, 4]])
        XCTAssertEqual(out, [
            Voiceprint(speaker: "S1", model: DiarizationMapper.voiceprintModel, seconds: 4.5, vector: [0.6, 0.8]),
            Voiceprint(speaker: "S2", model: DiarizationMapper.voiceprintModel, seconds: 1.5, vector: [0, 1]),
        ])
    }

    func testAZeroOrNonFiniteOrMissingVectorGivesNoVoiceprint() {
        let raw = (0..<5).map { RawSpeakerTurn(speakerId: "\($0)", start: Double($0), end: Double($0) + 1) }
        let out = DiarizationMapper.voiceprints(
            from: raw, voices: ["0": [0, 0], "1": [1, .nan], "2": [.infinity, 1], "3": [], "4": [2, 0]])
        XCTAssertEqual(out.map(\.speaker), ["S5"])
        XCTAssertEqual(out.first?.vector, [1, 0])
        // A turn that is left out of the turns gives no speech to a voiceprint either.
        XCTAssertEqual(DiarizationMapper.voiceprints(from: [RawSpeakerTurn(speakerId: "0", start: 3, end: 3)],
                                                     voices: ["0": [1, 0]]), [])
    }

    func testAtMostAHundredSpeakers() {
        let raw = (0..<120).map { RawSpeakerTurn(speakerId: "\($0)", start: Double($0), end: Double($0) + 1) }
        let voices = Dictionary(uniqueKeysWithValues: raw.map { ($0.speakerId, [Float(1)]) })
        let out = DiarizationMapper.voiceprints(from: raw, voices: voices)
        XCTAssertEqual(out.count, 100)
        XCTAssertEqual(out.last?.speaker, "S100")
    }

    func testNothingIsAskedOfTheEngineNorSentWithoutTheOption() async throws {
        let file = URL(fileURLWithPath: "/dev/null")
        let without = try await runDiarization(fileURL: file, diarizer: diarizer)
        XCTAssertEqual(diarizer.voicesAsked, 0)
        XCTAssertEqual(without.voiceprints, [])
        let with = try await runDiarization(fileURL: file, diarizer: diarizer, voiceprints: true)
        XCTAssertEqual(diarizer.voicesAsked, 1)
        XCTAssertEqual(with.voiceprints.map(\.speaker), ["S1", "S2"])
        XCTAssertEqual(with.turns, without.turns)

        let line = try Output.encodeLine(.diarization(meetingId: "m", turns: without.turns, voiceprints: without.voiceprints))
        XCTAssertFalse(String(decoding: line, as: UTF8.self).contains("voiceprints"))
    }

    func testTheOptionIsReadFromBothCommands() {
        XCTAssertEqual(CommandParser.parse(#"{"cmd":"diarize","meeting_id":"m","audio_dir":"/a","voiceprints":true}"#),
                       .success(.diarize(meetingId: "m", audioDir: "/a", voiceprints: true)))
        XCTAssertEqual(CommandParser.parse(#"{"cmd":"transcribe_file","request_id":"r","file":"/a.m4a","audio_dir":"/b","language":"fr","diarize":true,"voiceprints":true}"#),
                       .success(.transcribeFile(FileTranscriptionRequest(requestId: "r", file: "/a.m4a", audioDir: "/b", language: "fr",
                                                                         diarize: true, voiceprints: true))))
    }

    /// A voiceprint is personal data: printing a message (a log line) never shows its numbers.
    func testPrintingAMessageNeverShowsTheVector() {
        let message = OutgoingMessage.diarization(meetingId: "m", turns: [], voiceprints: [
            Voiceprint(speaker: "S1", model: "a", seconds: 2, vector: [0.125, 0.875]),
        ])
        var dumped = ""
        dump(message, to: &dumped)
        for text in ["\(message)", String(reflecting: message), dumped] {
            XCTAssertFalse(text.contains("0.125") || text.contains("0.875"), text)
        }
    }

    func testTheControllerSendsVoiceprintsWhenAsked() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("khairan-voices-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        XCTAssertTrue(FileManager.default.createFile(atPath: dir.appendingPathComponent("them.wav").path, contents: Data()))
        let sent = SentLines()
        let controller = Controller(output: Output(writer: sent.write), backend: VoicedBackend())

        await controller.handle(.diarize(meetingId: "m", audioDir: dir.path, voiceprints: true))
        for _ in 0..<200 where sent.all().isEmpty { try await Task.sleep(nanoseconds: 50_000_000) }

        let voiceprints = try XCTUnwrap(sent.all().first?["voiceprints"] as? [[String: Any]])
        XCTAssertEqual(voiceprints.compactMap { $0["speaker"] as? String }, ["S1", "S2"])
        XCTAssertEqual(voiceprints.first?["vector"] as? [Double], [0.6, 0.8])
    }

    /// In the app, the diarization runs in the job process, which reads the command line itself.
    func testTheOptionReachesTheJobProcess() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("khairan-voices-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        XCTAssertTrue(FileManager.default.createFile(atPath: dir.appendingPathComponent("them.wav").path, contents: Data()))
        let sent = SentLines()
        let output = Output(writer: sent.write)
        let controller = Controller(output: output, backend: VoicedBackend())

        await controller.runJob(line: #"{"cmd":"diarize","meeting_id":"m","audio_dir":"\#(dir.path)","voiceprints":true}"#)
        output.drain()

        XCTAssertEqual((sent.all().first?["voiceprints"] as? [[String: Any]])?.count, 2)
    }
}

private final class SentLines {
    private let lock = NSLock()
    private var messages: [[String: Any]] = []

    func write(_ data: Data) -> Bool {
        if let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] {
            lock.lock(); messages.append(object); lock.unlock()
        }
        return true
    }

    func all() -> [[String: Any]] {
        lock.lock(); defer { lock.unlock() }
        return messages
    }
}
