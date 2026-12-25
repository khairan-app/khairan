// What the app and its widgets share: a folder, and how each tells the other. Compiled three times, in the plugin, in the app
// and in the extension that draws the widgets (`gen/apple/Island`).

import Foundation

enum WidgetFolder {
  static let group = "group.app.khairan.mobile"
  /// Heard by the app, if it runs, when something was ticked.
  static let ticked = "app.khairan.mobile.ticked"

  /// `nil`: the app was built without the right to share a folder, and has no widget.
  static var url: URL? {
    FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?.appending(path: "widgets", directoryHint: .isDirectory)
  }

  static var ticks: URL? { url?.appending(path: "ticks", directoryHint: .isDirectory) }
}

/// What a button leaves for the app, in the app's own settings. The system runs the button in the app, maybe before the app is ready
/// to hear of it.
private enum Left {
  static func leave(_ what: [String: String], for key: String, at: Date) {
    UserDefaults.standard.set(what.merging(["at": String(at.timeIntervalSince1970)]) { $1 }, forKey: key)
  }

  /// Once. What was left by an app that did not start is not done the next day.
  static func take(_ key: String) -> [String: String]? {
    guard let kept = UserDefaults.standard.dictionary(forKey: key) as? [String: String] else { return nil }
    UserDefaults.standard.removeObject(forKey: key)
    return Date().timeIntervalSince1970 - (Double(kept["at"] ?? "") ?? 0) < 60 ? kept : nil
  }
}

/// What a button of a widget or of the Control Centre opens.
enum LeftToOpen {
  static let left = Notification.Name("app.khairan.left.to.open")
  private static let key = "khairan.left.to.open"

  static func leave(_ open: String, _ id: String?) {
    Left.leave(["open": open, "id": id ?? ""], for: key, at: .now)
    NotificationCenter.default.post(name: left, object: nil)
  }

  static func take() -> (open: String, id: String?)? {
    guard let kept = Left.take(key), let open = kept["open"] else { return nil }
    return (open, kept["id"].flatMap { $0.isEmpty ? nil : $0 })
  }
}

/// A button of the recording, on the island, on the lock screen or on a widget: `mark`, `pause`, `resume` or `stop`. The system may
/// have ended the app during a pause: « Reprendre » then starts it again.
enum LeftToAsk {
  static let left = Notification.Name("app.khairan.left.to.ask")
  private static let key = "khairan.left.to.ask"
  private static let answered = "khairan.microphone.answered"

  static func leave(_ what: String, at: Date = .now) {
    UserDefaults.standard.removeObject(forKey: answered)
    Left.leave(["what": what], for: key, at: at)
    NotificationCenter.default.post(name: left, object: nil)
  }

  static func take() -> String? { Left.take(key)?["what"] }

  /// Whether the microphone opened since. `nil`: it has not answered yet.
  static var opened: Bool? { UserDefaults.standard.object(forKey: answered) as? Bool }

  static func answer(_ opened: Bool) { UserDefaults.standard.set(opened, forKey: answered) }
}
