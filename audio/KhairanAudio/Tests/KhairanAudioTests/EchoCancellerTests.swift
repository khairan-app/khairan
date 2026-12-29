import Foundation
import XCTest
@testable import KhairanAudioKit

private final class NoSpeechBackend: SpeechBackend {
    let asrName = "test"
    func loadRecognizer() async throws -> SpeechRecognizer { throw SpeechModelError.unavailable("unused") }
    func loadVADFactory() async throws -> () -> VoiceActivityDetector { throw SpeechModelError.unavailable("unused") }
    func loadDiarizer() async throws -> SpeakerDiarizer { throw SpeechModelError.unavailable("unused") }
}

final class EchoCancellerTests: XCTestCase {
    private static let rate = AudioFormat.sampleRateInt

    /// A made-up voice: syllables whose pitch glides, each with its loudness and its length, as in the tests of the shared
    /// canceller (`khairan-audio-common`, `aec.rs`). `seed` makes another one.
    private func voice(seconds: Int, seed: UInt32 = 1) -> [Float] {
        var x = seed
        func draw(_ low: Float, _ high: Float) -> Float {
            x = x &* 1_664_525 &+ 1_013_904_223
            return low + (high - low) * Float((x >> 8) % 1000) / 1000
        }
        var out: [Float] = []
        while out.count < seconds * Self.rate {
            let length = Int(draw(1600, 4600))
            let (pitch, glide, loud) = (draw(100, 220), draw(-0.3, 0.3), draw(0.05, 0.2))
            var phase: Float = 0
            for i in 0..<length {
                let along = Float(i) / Float(length)
                phase += 2 * .pi * pitch * (1 + glide * along) / Float(Self.rate)
                var sample: Float = 0
                for k in 1..<20 { sample += sinf(phase * Float(k)) / Float(k) }
                out.append(loud * sample * sinf(.pi * along))
            }
            out += [Float](repeating: 0, count: 800)
        }
        return Array(out.prefix(seconds * Self.rate))
    }

    /// The microphone next to loudspeakers: the call `late` samples after it was played, at half its strength.
    private func echo(of call: [Float], late: Int = 320) -> [Float] {
        [Float](repeating: 0, count: late) + call.dropLast(late).map { $0 * 0.5 }
    }

    private func energy(_ samples: some Sequence<Float>) -> Double {
        samples.reduce(0) { $0 + Double($1) * Double($1) }
    }

    func testTheCallIsTakenOutOfTheMicrophone() throws {
        let canceller = try XCTUnwrap(EchoCanceller())
        let call = voice(seconds: 10)
        let mic = echo(of: call)
        var out: [Float] = []
        for start in stride(from: 0, to: call.count, by: 320) {
            canceller.render(Array(call[start..<start + 320]))
            out += canceller.capture(Array(mic[start..<start + 320]))
        }
        // It settles in four seconds.
        let settled = 4 * Self.rate
        XCTAssertLessThan(energy(out[settled...]) / energy(mic[settled...]), 0.001)
    }

    func testTheMicrophoneComesBackWholeAndLate() throws {
        let canceller = try XCTUnwrap(EchoCanceller())
        let mic = voice(seconds: 1)
        XCTAssertEqual(canceller.capture([]).count, 0)
        // Blocks of any size: what is not returned yet is what waits, as it came.
        var returned = 0
        for start in stride(from: 0, to: mic.count, by: 441) { returned += canceller.capture(Array(mic[start..<min(start + 441, mic.count)])).count }
        let waiting = canceller.waiting
        XCTAssertEqual(returned + waiting.count, mic.count + 960, "60 ms of silence come first")
        XCTAssertEqual(waiting, Array(mic.suffix(waiting.count)))
    }

    func testWantedButWithHeadphones() {
        XCTAssertTrue(EchoCanceller.wanted(headphones: false, environment: [:]))
        XCTAssertTrue(EchoCanceller.wanted(headphones: nil, environment: [:]), "an output that does not tell may be loudspeakers")
        XCTAssertFalse(EchoCanceller.wanted(headphones: true, environment: [:]))
        XCTAssertTrue(EchoCanceller.wanted(headphones: true, environment: ["KHAIRAN_AEC": "1"]))
        XCTAssertFalse(EchoCanceller.wanted(headphones: false, environment: ["KHAIRAN_AEC": "0"]))
    }

    // MARK: In a meeting

    /// What `me.wav` holds of a meeting: the call as `them`, and `mic` as the microphone hears it. A room meeting opens no tap,
    /// and no microphone before the permission is answered: the test gives both sounds.
    @available(macOS 14.2, *)
    private func recorded(call: [Float], mic: [Float], echoCancellation: Bool) async throws -> [Float] {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("khairan-echo-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let session = CaptureSession(
            config: CaptureSession.Config(vocabulary: [], silenceMs: 400, keepAudio: true, audioDir: dir, room: true, language: "fr"),
            output: Output(writer: { _ in true }),
            permissions: PermissionsTracker(),
            models: SpeechModels(backend: NoSpeechBackend(), forceEnergyVAD: true)
        )
        session.start(tapSource: .empty, micPermission: .unknown)
        session.setEchoCancellation(echoCancellation)
        for start in stride(from: 0, to: call.count, by: 320) {
            session.feedTapSamplesForTesting(Array(call[start..<start + 320]))
            session.feedMicSamplesForTesting(Array(mic[start..<start + 320]))
        }
        await session.stop()
        let wav = try Data(contentsOf: dir.appendingPathComponent("me.wav"))
        return Data(wav.dropFirst(44)).withUnsafeBytes { raw in raw.bindMemory(to: Int16.self).map { Float(Int16(littleEndian: $0)) / 32768 } }
    }

    @available(macOS 14.2, *)
    func testOnLoudspeakersTheOthersAreNotRecordedAsMe() async throws {
        let call = voice(seconds: 10)
        let mic = echo(of: call)
        let settled = 4 * Self.rate
        // Without it, the others are in the user's recording: the check after this one is not vacuous.
        let without = try await recorded(call: call, mic: mic, echoCancellation: false)
        XCTAssertGreaterThan(energy(without.dropFirst(settled)) / energy(mic[settled...]), 0.9)
        let with = try await recorded(call: call, mic: mic, echoCancellation: true)
        XCTAssertLessThan(energy(with.dropFirst(settled)) / energy(mic[settled...]), 0.001)
    }

    @available(macOS 14.2, *)
    func testTheUserIsHeardOverTheCall() async throws {
        // The user speaks from the sixth to the eighth second, while the others go on.
        let call = voice(seconds: 10)
        var own = [Float](repeating: 0, count: call.count)
        let said = voice(seconds: 2, seed: 7)
        own.replaceSubrange(6 * Self.rate..<8 * Self.rate, with: said)
        let mic = zip(echo(of: call), own).map { $0 + $1 }
        let me = try await recorded(call: call, mic: mic, echoCancellation: true)
        let kept = energy(me[6 * Self.rate..<8 * Self.rate]) / energy(said)
        XCTAssertGreaterThan(kept, 0.3, "the voice goes through")
        XCTAssertLessThan(energy(me[(4 * Self.rate)..<(6 * Self.rate)]) / energy(mic[(4 * Self.rate)..<(6 * Self.rate)]), 0.001)
    }

    /// The canceller holds the last instants back: a dictation ends with the word that was being said.
    @available(macOS 14.2, *)
    func testADictationEndsWithWhatTheCancellerStillHolds() async throws {
        let session = CaptureSession(
            config: CaptureSession.Config(vocabulary: [], silenceMs: 400, keepAudio: false, audioDir: nil, room: true),
            output: Output(writer: { _ in true }),
            permissions: PermissionsTracker(),
            models: SpeechModels(backend: NoSpeechBackend(), forceEnergyVAD: true)
        )
        session.start(tapSource: .empty, micPermission: .unknown)
        session.setEchoCancellation(true)
        session.startDictation()
        let said = voice(seconds: 1)
        session.feedMicSamplesForTesting(said)
        let dictated = session.finishDictation()
        XCTAssertEqual(dictated.count, said.count + 960)
        XCTAssertEqual(Array(dictated.suffix(960)), Array(said.suffix(960)))
        await session.stop()
    }
}

final class HeadphonesTests: XCTestCase {
    private func told(_ terminals: [UInt32], source: String? = nil) -> Bool? {
        AudioDeviceCatalog.isHeadphones(terminalTypes: terminals, dataSource: source.map(AudioDeviceCatalog.fourCC))
    }

    func testOutputsAsMacOSDescribesThem() {
        // Read on a MacBook Pro: its loudspeakers, Bluetooth earphones, a screen, Teams' virtual output.
        XCTAssertEqual(told([0x0301], source: "ispk"), false)
        XCTAssertEqual(told([AudioDeviceCatalog.fourCC("hdph")]), true)
        XCTAssertNil(told([0]))
        XCTAssertEqual(told([AudioDeviceCatalog.fourCC("spkr")]), false)
        // The jack, and USB headsets.
        XCTAssertEqual(told([0x0302], source: "hdpn"), true)
        XCTAssertEqual(told([0x0402]), true)
        XCTAssertNil(told([]))
    }
}
