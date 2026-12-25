// The buttons of the widgets and of the Control Centre that open the app somewhere. In both targets: the extension draws them,
// the app does what they say. They start nothing.

import AppIntents

struct OpenKhairan: AppIntent {
  static let title: LocalizedStringResource = "Khairan"
  static let isDiscoverable = false
  static let supportedModes: IntentModes = .foreground

  /// `before`, `new`, `list` or `photo` (`Opened` in the plugin's `lib.rs`).
  @Parameter(title: "Page") var open: String
  @Parameter(title: "Meeting") var id: String?

  init() {}

  init(_ open: String, _ id: String? = nil) {
    self.open = open
    self.id = id
  }

  @MainActor
  func perform() async throws -> some IntentResult {
    LeftToOpen.leave(open, id)
    return .result()
  }
}
