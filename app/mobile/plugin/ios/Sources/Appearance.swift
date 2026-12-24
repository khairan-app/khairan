// Light, dark, or as the system says: `prefers-color-scheme` in the page follows the window.

import UIKit
import WebKit

@MainActor
enum Appearance {
  /// The clock follows the screen that holds the page, and the page the window: only the first is told that it is dark.
  static func lightClock(_ on: Bool, screen: UIViewController, page: WKWebView) {
    page.overrideUserInterfaceStyle = on ? (page.window?.traitCollection.userInterfaceStyle ?? .unspecified) : .unspecified
    screen.overrideUserInterfaceStyle = on ? .dark : .unspecified
    screen.setNeedsStatusBarAppearanceUpdate()
  }

  static func apply(_ mode: String) {
    let style: UIUserInterfaceStyle =
      switch mode {
      case "light": .light
      case "dark": .dark
      default: .unspecified
      }
    for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
      for window in scene.windows { window.overrideUserInterfaceStyle = style }
    }
  }
}
