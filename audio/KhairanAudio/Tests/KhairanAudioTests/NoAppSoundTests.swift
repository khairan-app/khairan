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
    /// answered yet) and no tap (no app has any sound). `systemAudio`: what macOS answers for the sound of the apps.
    @available(macOS 14.2, *)
    private func told(_ source: TapSource, systemAudio: PermissionValue = .granted) async -> [String] {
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
            permissions: PermissionsTracker(preflight: { systemAudio }),
            models: SpeechModels(backend: NoBackend(), forceEnergyVAD: true),
            tapMode: .apps
        )
        session.start(tapSource: source, micPermission: .unknown)
        await session.stop()
        output.drain()
        lock.lock(); defer { lock.unlock() }
        return said
    }

    @available(macOS 14.2, *)
    func testNoCallAppHasAnySoundYet() async {
        // The core translates these words (`i18n_messages.rs`), the same as those of the two other sidecars.
        let expected = "no_app_sound: Seul votre micro est transcrit pour l'instant : aucun son ne vient de Zoom, Slack. Les autres participants le seront dès qu'on les entendra. Appel dans une autre app (un navigateur…) ? Cochez-la dans Réglages → Audio & transcription."
        let said = await told(TapSource(appNames: ["Zoom", "Slack"], processes: []))
        XCTAssertEqual(said, [expected])
    }

    /// They would not be heard once the call begins: only the refusal is told.
    @available(macOS 14.2, *)
    func testTheSoundOfTheAppsIsRefused() async {
        let said = await told(TapSource(appNames: ["Zoom"], processes: []), systemAudio: .denied)
        XCTAssertEqual(said.map { $0.prefix { $0 != ":" } }, ["system_audio_denied"])
    }

    /// The core cuts a longer message (`ERROR_MESSAGE_MAX_CHARS`, 300), and would then no longer know it.
    @available(macOS 14.2, *)
    func testAMessageNamesTheFirstAppsOfALongList() async {
        let known = ["Microsoft Teams", "Slack", "Zoom", "Webex", "Discord", "Navigateur (Google Meet…)"]
        XCTAssertEqual(TapSource(appNames: known, processes: []).label, known.joined(separator: ", "))
        XCTAssertEqual(TapSource(appNames: known + ["Visio maison"], processes: []).label, "Microsoft Teams, Slack, Zoom, Webex, Discord…")
        XCTAssertEqual(TapSource.empty.label, "aucune app")
        for apps in [known, [String(repeating: "é", count: 120), "Zoom"]] {
            let said = await told(TapSource(appNames: apps, processes: []))
            XCTAssertEqual(said.count, 1)
            XCTAssertLessThanOrEqual(said[0].count, "no_app_sound: ".count + 300)
        }
    }

    @available(macOS 14.2, *)
    func testNoAppIsWatched() async {
        let said = await told(.empty)
        XCTAssertEqual(said.count, 1)
        XCTAssertTrue(said.first?.hasPrefix("tap_failed: Aucune app de visio n'est surveillée") == true, "\(said)")
    }
}
