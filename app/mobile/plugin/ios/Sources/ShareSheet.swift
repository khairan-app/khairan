// The system's share sheet, on what the user chose to share.

import UIKit

/// The text, with the title as the subject of a mail.
private final class SharedText: NSObject, UIActivityItemSource {
  let title: String
  let text: String

  init(title: String, text: String) {
    self.title = title
    self.text = text
  }

  func activityViewControllerPlaceholderItem(_ controller: UIActivityViewController) -> Any { text }

  func activityViewController(_ controller: UIActivityViewController, itemForActivityType type: UIActivity.ActivityType?) -> Any? { text }

  func activityViewController(_ controller: UIActivityViewController, subjectForActivityType type: UIActivity.ActivityType?) -> String {
    title
  }
}

/// Shown over the app's own window, from a window of its own: opened from the app's controller,
/// iOS 27 lays the sheet out as if the phone were lying down (856 points wide on a screen of 402)
/// and squeezes it into the right half of the screen.
@MainActor
enum ShareSheet {
  private static var window: UIWindow?

  static func show(title: String, text: String, from screen: UIViewController) {
    present([SharedText(title: title, text: text)], from: screen) {}
  }

  /// A file made to be shared: removed once the sheet is closed.
  static func show(file: URL, from screen: UIViewController) {
    show(files: [file], from: screen)
  }

  /// The same for several at once.
  static func show(files: [URL], from screen: UIViewController) {
    present(files, from: screen) { files.forEach { try? FileManager.default.removeItem(at: $0) } }
  }

  private static func present(_ items: [Any], from screen: UIViewController, closed: @escaping () -> Void) {
    guard let scene = screen.view.window?.windowScene else { return closed() }
    let host = UIViewController()
    let over = UIWindow(windowScene: scene)
    over.rootViewController = host
    // Light or dark as chosen in the app, which only told the windows of the moment.
    over.overrideUserInterfaceStyle = screen.view.window?.overrideUserInterfaceStyle ?? .unspecified
    over.makeKeyAndVisible()
    window = over
    let sheet = UIActivityViewController(activityItems: items, applicationActivities: nil)
    sheet.completionWithItemsHandler = { activity, done, _, _ in
      // Closing one of the choices (« Mail ») without using it leaves the sheet open.
      guard activity == nil || done else { return }
      closed()
      window?.isHidden = true
      window = nil
      screen.view.window?.makeKey()
    }
    sheet.popoverPresentationController?.sourceView = host.view
    host.present(sheet, animated: true)
  }
}
