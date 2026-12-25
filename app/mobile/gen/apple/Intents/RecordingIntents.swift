// The buttons of the island and of the lock screen. The system runs them in the app, which hears them (`Outside.swift` of
// the plugin). In both targets: the extension draws the buttons, the app does what they say.

import AppIntents
import Foundation

/// What the widgets' file says of the recording, once `until` is true of it: iOS draws a widget again as soon as its button has
/// answered, and would show the recording as it was before.
private struct Written: Decodable {
  struct Live: Decodable { let paused: Bool }
  let live: Live?
}

private func written(until said: (Written.Live?) -> Bool) async {
  guard let file = WidgetFolder.url?.appending(path: "glance.json") else { return }
  for _ in 0..<30 {
    guard let data = try? Data(contentsOf: file), let written = try? JSONDecoder().decode(Written.self, from: data) else { return }
    if said(written.live) { return }
    try? await Task.sleep(for: .milliseconds(100))
  }
}

private func ask(_ what: String, until said: (Written.Live?) -> Bool = { _ in true }) async {
  LeftToAsk.leave(what)
  await written(until: said)
}

struct MarkMoment: LiveActivityIntent {
  static let title: LocalizedStringResource = "Mark"
  static let isDiscoverable = false
  func perform() async throws -> some IntentResult {
    await ask("mark")
    return .result()
  }
}

struct PauseRecording: LiveActivityIntent {
  static let title: LocalizedStringResource = "Pause"
  static let isDiscoverable = false
  func perform() async throws -> some IntentResult {
    await ask("pause") { $0?.paused != false }
    return .result()
  }
}

/// iOS lets the app open the microphone again without being on the screen, as long as the activity is there. It may have ended the app
/// meanwhile and start it for this, and freezes it again soon after the end of `perform`: that waits for the microphone.
struct ResumeRecording: AudioRecordingIntent, LiveActivityIntent {
  static let title: LocalizedStringResource = "Resume"
  static let isDiscoverable = false
  private static let longest = Duration.seconds(15)

  func perform() async throws -> some IntentResult {
    LeftToAsk.leave("resume")
    let until = ContinuousClock.now + Self.longest
    while LeftToAsk.opened == nil, .now < until { try? await Task.sleep(for: .milliseconds(100)) }
    if LeftToAsk.opened == true { await written { $0?.paused == false } }
    return .result()
  }
}

struct StopRecording: LiveActivityIntent {
  static let title: LocalizedStringResource = "Stop"
  static let isDiscoverable = false
  func perform() async throws -> some IntentResult {
    await ask("stop") { $0 == nil }
    return .result()
  }
}
