// Light, dark, or as the system says: `prefers-color-scheme` in the page follows the window.

import UIKit

enum Appearance {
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
