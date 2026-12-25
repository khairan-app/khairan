// An action ticked on a widget. The system runs this in the extension, not in the app: the core is not here, and the core is the
// only one that writes. One small file says what was ticked; the app takes it in when it runs, before anything else.

import AppIntents
import Foundation

struct TickAction: AppIntent {
  static let title: LocalizedStringResource = "Tick"
  static let isDiscoverable = false

  @Parameter(title: "Action") var action: Int
  @Parameter(title: "Done") var done: Bool

  init() {}

  init(_ action: Int, done: Bool) {
    self.action = action
    self.done = done
  }

  func perform() async throws -> some IntentResult {
    guard let ticks = WidgetFolder.ticks else { return .result() }
    try FileManager.default.createDirectory(at: ticks, withIntermediateDirectories: true)
    let new = ticks.appending(path: "\(action).new")
    try Tick(done: done, at: .now).text.write(to: new, atomically: false, encoding: .utf8)
    guard rename(new.path, ticks.appending(path: "\(action)").path) == 0 else { throw CocoaError(.fileWriteUnknown) }
    CFNotificationCenterPostNotification(CFNotificationCenterGetDarwinNotifyCenter(), .init(WidgetFolder.ticked as CFString), nil, nil, true)
    return .result()
  }
}
