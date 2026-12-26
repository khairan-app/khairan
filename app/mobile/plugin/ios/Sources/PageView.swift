// The web view that shows the interface: it fills the screen and leaves the keyboard to the page.

import ObjectiveC
import UIKit
import WebKit

enum PageView {
  static func prepare(_ webview: WKWebView) {
    // The page draws under the status bar and the home indicator, and scrolls its own parts.
    webview.scrollView.contentInsetAdjustmentBehavior = .never
    webview.scrollView.bounces = false
    webview.scrollView.isScrollEnabled = false
    // No white flash before the first drawing, in dark.
    webview.isOpaque = false
    webview.backgroundColor = .systemBackground
    webview.allowsLinkPreview = false
    removeFormBar(webview)
  }

  /// The bar iOS adds above the keyboard in a web page (previous, next, done) would sit on the
  /// note's own format bar. The view that owns it is private, so its class is subclassed at run
  /// time; if iOS changes it, the bar comes back and nothing else changes.
  private static func removeFormBar(_ webview: WKWebView) {
    guard let content = webview.scrollView.subviews.first(where: { String(describing: type(of: $0)).hasPrefix("WKContent") }),
      let original = object_getClass(content)
    else { return }
    let name = "KhairanPageContent"
    let bare: AnyClass
    if let known = NSClassFromString(name) {
      bare = known
    } else {
      guard let made = objc_allocateClassPair(original, name, 0) else { return }
      let none: @convention(block) (AnyObject) -> UIView? = { _ in nil }
      class_addMethod(made, #selector(getter: UIResponder.inputAccessoryView), imp_implementationWithBlock(none), "@@:")
      objc_registerClassPair(made)
      bare = made
    }
    object_setClass(content, bare)
  }
}
