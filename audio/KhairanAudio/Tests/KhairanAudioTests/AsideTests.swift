import Foundation
import XCTest
@testable import KhairanAudioKit

/// #1449: the core is told when an aside starts and ends, on the clock of the recording, so that
/// the kept audio can leave out what was said meanwhile.
final class AsideTests: XCTestCase {
    private final class UnusedBackend: SpeechBackend {
        let asrName = "test"
        func loadRecognizer() async throws -> SpeechRecognizer { throw SpeechModelError.unavailable("unused") }
        func loadVADFactory() async throws -> () -> VoiceActivityDetector { throw SpeechModelError.unavailable("unused") }
        func loadDiarizer() async throws -> SpeakerDiarizer { throw SpeechModelError.unavailable("unused") }
    }

    private final class Lines: @unchecked Sendable {
        private let lock = NSLock()
        private var lines: [Data] = []
        func add(_ line: Data) { lock.lock(); defer { lock.unlock() }; lines.append(line) }
        func asides() -> [(on: Bool, t: Double)] {
            lock.lock(); defer { lock.unlock() }
            return lines.compactMap { line in
                guard let json = try? JSONSerialization.jsonObject(with: line) as? [String: Any],
                      json["type"] as? String == "aside",
                      let on = json["on"] as? Bool, let t = json["t"] as? Double
                else { return nil }
                return (on, t)
            }
        }
    }

    @available(macOS 14.2, *)
    func testAsideIsAnnouncedWhenItChangesOnly() async {
        let lines = Lines()
        let output = Output(writer: { lines.add($0); return true })
        let session = CaptureSession(
            config: CaptureSession.Config(vocabulary: [], silenceMs: 400, keepAudio: false, audioDir: nil, room: true, language: "fr"),
            output: output,
            permissions: PermissionsTracker(),
            models: SpeechModels(backend: UnusedBackend(), forceEnergyVAD: true)
        )
        // Pipelines running, no real microphone (the permission is not answered yet).
        session.start(tapSource: .empty, micPermission: .unknown)
        session.setAside(false)
        session.setAside(true)
        session.setAside(true)
        session.setAside(false)
        session.setAside(false)
        await session.stop()
        output.drain()
        let asides = lines.asides()
        XCTAssertEqual(asides.map(\.on), [true, false])
        XCTAssertGreaterThanOrEqual(asides.first?.t ?? -1, 0)
        XCTAssertGreaterThanOrEqual(asides.last?.t ?? -1, asides.first?.t ?? 0)
    }
}
