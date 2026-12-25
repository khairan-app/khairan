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

/// What a button of a widget or of the Control Centre opens. The system runs the button in the app, maybe before the app is
/// ready to hear of it: it is left there.
enum LeftToOpen {
  static let left = Notification.Name("app.khairan.left.to.open")
  private static let key = "khairan.left.to.open"

  static func leave(_ open: String, _ id: String?) {
    UserDefaults.standard.set(["open": open, "id": id ?? "", "at": String(Date().timeIntervalSince1970)], forKey: key)
    NotificationCenter.default.post(name: left, object: nil)
  }

  /// Once. What was left by an app that did not start is not opened the next day.
  static func take() -> (open: String, id: String?)? {
    guard let kept = UserDefaults.standard.dictionary(forKey: key) as? [String: String], let open = kept["open"] else { return nil }
    UserDefaults.standard.removeObject(forKey: key)
    guard Date().timeIntervalSince1970 - (Double(kept["at"] ?? "") ?? 0) < 60 else { return nil }
    return (open, kept["id"].flatMap { $0.isEmpty ? nil : $0 })
  }
}
