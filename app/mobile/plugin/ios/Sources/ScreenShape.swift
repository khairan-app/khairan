// The fold of the screen, and what the system keeps of it for its clock and its camera: iOS tells a view, not a web page.
// Also which way up the app may be held. Only the public interfaces; before iOS 27.1 the screen is flat.

import UIKit
import WebKit

struct ShapeBox: Encodable, Equatable {
  let x, y, width, height: Double
  init(_ frame: CGRect) { (x, y, width, height) = (frame.minX, frame.minY, frame.width, frame.height) }
}

struct FoldBox: Encodable, Equatable {
  let x, y, width, height: Double
  /// Half open: on a table, or held like a book.
  let half: Bool
  init(_ frame: CGRect, half: Bool) { (x, y, width, height, self.half) = (frame.minX, frame.minY, frame.width, frame.height, half) }
}

struct Shape: Encodable, Equatable {
  var fold: FoldBox?
  var taken: [ShapeBox] = []
  /// Up, whatever the page can tell from its own size.
  var keyboard = false
}

/// Over the page, seen and touched by nobody: iOS lays it out again whenever the phone is folded, turned or shared.
final class ScreenShape: UIView {
  private var shape = Shape()
  private weak var page: WKWebView?
  /// The window whose controller was given to it again.
  private weak var settled: UIWindow?
  /// Less than this is the bar of a keyboard that is plugged in.
  private static let keyboardHeight = 120.0

  /// What it is now, with the keyboard: that one comes and goes without a word to the page, which asks when it needs to know.
  var now: Shape {
    var now = shape
    now.keyboard = keyboardLayoutGuide.layoutFrame.height - safeAreaInsets.bottom > Self.keyboardHeight
    return now
  }

  static func follow(_ page: WKWebView) -> ScreenShape {
    let view = ScreenShape(frame: page.bounds)
    view.page = page
    view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    view.isUserInteractionEnabled = false
    view.isAccessibilityElement = false
    page.addSubview(view)
    // Followed from its first use on.
    _ = view.keyboardLayoutGuide
    return view
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    holdable()
    let now = look()
    guard now != shape else { return }
    shape = now
    page?.evaluateJavaScript("window.dispatchEvent(new Event('shapechange'))", completionHandler: nil)
  }

  private func look() -> Shape {
    var now = Shape()
    // The names came with the SDK of iOS 27.1, which an older Xcode does not have.
    #if compiler(>=6.4)
      if #available(iOS 27.1, *) {
        let fold = reservedRegions(kind: .division, options: .includeInactive).first
        // Around the fold itself, iOS keeps a margin for the fingers. Flat, nothing of it is hidden and nobody feels it.
        now.fold = fold.map { FoldBox($0.isActive ? $0.frame : $0.frame.inset(by: $0.margins), half: $0.isActive) }
        now.taken = reservedRegions(kind: .occlusion).map { ShapeBox($0.frame) }
      }
    #endif
    return now
  }

  /// An ordinary phone stays upright, as before. A screen as wide as a tablet, or nearly as wide as it is high (a folding phone,
  /// open or closed), is held as one likes.
  static func turns(_ screen: CGSize) -> Bool {
    let (short, long) = (min(screen.width, screen.height), max(screen.width, screen.height))
    return short >= 600 || long < short * 1.7
  }

  private func holdable() {
    guard let window, let screen = window.windowScene?.screen.bounds.size, let page = window.rootViewController else { return }
    if Self.turns(screen) { settle(window) }
    let mask: UIInterfaceOrientationMask = Self.turns(screen) ? .all : .portrait
    // The controller is the one of `tao`, which has a setter for it.
    guard page.supportedInterfaceOrientations != mask, page.responds(to: NSSelectorFromString("setSupportedInterfaceOrientations:")) else { return }
    page.setValue(mask.rawValue, forKey: "supportedInterfaceOrientations")
    page.setNeedsUpdateOfSupportedInterfaceOrientations()
  }

  /// `tao` gives the window its controller before the window has a scene. The inner screen of an iPhone Duo then has, for as long as the app
  /// lives, the margins of bars across the top, while iOS draws the clock and the network on the right, over the buttons of the page. Given
  /// again once the window is in its scene, the controller has the margins of what is drawn. Once, when the app starts: nobody writes yet.
  private func settle(_ window: UIWindow) {
    guard #available(iOS 27.1, *), settled !== window else { return }
    settled = window
    DispatchQueue.main.async {
      guard let page = window.rootViewController else { return }
      window.rootViewController = nil
      window.rootViewController = page
    }
  }
}
