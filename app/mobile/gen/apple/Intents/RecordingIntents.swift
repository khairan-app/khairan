// The buttons of the island and of the lock screen. The system runs them in the app, which hears them (`Outside.swift` of
// the plugin). In both targets: the extension draws the buttons, the app does what they say.

import AppIntents
import Foundation

private func ask(_ what: String) {
  NotificationCenter.default.post(name: Notification.Name("app.khairan.recording.asked"), object: what)
}

struct MarkMoment: LiveActivityIntent {
  static let title: LocalizedStringResource = "Mark"
  static let isDiscoverable = false
  func perform() async throws -> some IntentResult {
    ask("mark")
    return .result()
  }
}

struct PauseRecording: LiveActivityIntent {
  static let title: LocalizedStringResource = "Pause"
  static let isDiscoverable = false
  func perform() async throws -> some IntentResult {
    ask("pause")
    return .result()
  }
}

/// iOS lets the app open the microphone again without being on the screen, as long as the activity is there.
struct ResumeRecording: AudioRecordingIntent, LiveActivityIntent {
  static let title: LocalizedStringResource = "Resume"
  static let isDiscoverable = false
  func perform() async throws -> some IntentResult {
    ask("resume")
    return .result()
  }
}

struct StopRecording: LiveActivityIntent {
  static let title: LocalizedStringResource = "Stop"
  static let isDiscoverable = false
  func perform() async throws -> some IntentResult {
    ask("stop")
    return .result()
  }
}
