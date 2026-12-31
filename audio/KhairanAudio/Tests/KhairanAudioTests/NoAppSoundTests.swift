import Foundation
import XCTest
@testable import KhairanAudioKit

/// Listening started before the call: the user is told that only their microphone is heard, which is no failure.
final class NoAppSoundTests: XCTestCase {
    private final class NoBackend: SpeechBackend {
        let asrName = "test"
        func loadRecognizer() async throws -> SpeechRecognizer { throw SpeechModelError.unavailable("no model") }
        func loadVADFactory() async throws -> () -> VoiceActivityDetector { throw SpeechModelError.unavailable("no model") }
        func loadDiarizer() async throws -> SpeakerDiarizer { throw SpeechModelError.unavailable("no model") }
    }

    /// What a session says at its start of the others' sound, `code: message`: no microphone is opened (its permission is not
    /// answered yet) and no tap (no app has any sound).
    @available(macOS 14.2, *)
    private func told(_ source: TapSource) async -> [String] {
        let lock = NSLock()
        var said: [String] = []
        let output = Output(writer: { line in
            if let json = (try? JSONSerialization.jsonObject(with: line)) as? [String: Any], json["type"] as? String == "error",
               let code = json["code"] as? String, let message = json["message"] as? String {
                lock.lock(); said.append("\(code): \(message)"); lock.unlock()
            }
            return true
        })
        let session = CaptureSession(
            config: CaptureSession.Config(vocabulary: [], silenceMs: 400, keepAudio: false, audioDir: nil, language: "fr"),
            output: output,
            permissions: PermissionsTracker(),
            models: SpeechModels(backend: NoBackend(), forceEnergyVAD: true)
        )
        session.start(tapSource: source, micPermission: .unknown)
        await session.stop()
        output.drain()
        lock.lock(); defer { lock.unlock() }
        return said.filter { !$0.hasPrefix("system_audio_denied") }
    }

    @available(macOS 14.2, *)
    func testNoCallAppHasAnySoundYet() async {
        // The core translates these words (`i18n_messages.rs`), the same as those of the two other sidecars.
        let expected = "no_app_sound: Seul votre micro est transcrit pour l'instant : aucun son ne vient de Zoom, Slack. Les autres participants le seront dès qu'on les entendra. Si l'appel est dans une autre app (le navigateur, par exemple), cochez-la dans Réglages → Audio & transcription."
        let said = await told(TapSource(appNames: ["Zoom", "Slack"], processes: []))
        XCTAssertEqual(said, [expected])
    }

    @available(macOS 14.2, *)
    func testNoAppIsWatched() async {
        let said = await told(.empty)
        XCTAssertEqual(said.count, 1)
        XCTAssertTrue(said.first?.hasPrefix("tap_failed: Aucune app de visio n'est surveillée") == true, "\(said)")
    }
}
