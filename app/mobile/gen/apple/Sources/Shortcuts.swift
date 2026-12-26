// What Siri and the Shortcuts app find of Khairan (#1459). In the app's target only: the extension has none of it. Each opens
// a page and nothing more: nothing is recorded, and the microphone stays closed, until the user touches the button there.

import AppIntents

struct OpenBeforeRecording: AppIntent {
  static let title: LocalizedStringResource = "record.name"
  static let description = IntentDescription("record.opens")
  static let supportedModes: IntentModes = .foreground

  @MainActor
  func perform() async throws -> some IntentResult {
    LeftToOpen.leave("before", nil)
    return .result()
  }
}

struct OpenNewNote: AppIntent {
  static let title: LocalizedStringResource = "note.name"
  static let description = IntentDescription("note.opens")
  static let supportedModes: IntentModes = .foreground

  @MainActor
  func perform() async throws -> some IntentResult {
    LeftToOpen.leave("new", nil)
    return .result()
  }
}

/// A phrase names the app: Siri takes no other. Its French is in `Strings/fr.lproj/AppShortcuts.strings`.
struct KhairanShortcuts: AppShortcutsProvider {
  static var appShortcuts: [AppShortcut] {
    AppShortcut(
      intent: OpenBeforeRecording(),
      phrases: ["Record a meeting in \(.applicationName)", "Record a meeting with \(.applicationName)"],
      shortTitle: "record.name", systemImageName: "microphone.fill")
    AppShortcut(
      intent: OpenNewNote(),
      phrases: ["New note in \(.applicationName)", "Write a note in \(.applicationName)"],
      shortTitle: "note.name", systemImageName: "square.and.pencil")
  }
}
