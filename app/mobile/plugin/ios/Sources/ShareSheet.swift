// The system's share sheet, on a text the user chose to share.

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

enum ShareSheet {
  static func show(title: String, text: String, from screen: UIViewController) {
    let sheet = UIActivityViewController(activityItems: [SharedText(title: title, text: text)], applicationActivities: nil)
    sheet.popoverPresentationController?.sourceView = screen.view
    screen.present(sheet, animated: true)
  }
}
