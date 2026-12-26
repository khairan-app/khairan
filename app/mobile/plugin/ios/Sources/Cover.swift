// What hides the screen while something confidential is on it, from the moment the app is about to leave the front:
// iOS takes the picture shown in its list of open apps just after.

import UIKit

@MainActor
final class Cover {
  var wanted = false
  private var window: UIWindow?
  private var watching: [any NSObjectProtocol] = []

  init() {
    let center = NotificationCenter.default
    watching = [
      center.addObserver(forName: UIApplication.willResignActiveNotification, object: nil, queue: .main) { [weak self] _ in
        MainActor.assumeIsolated { self?.show() }
      },
      center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
        MainActor.assumeIsolated { self?.hide() }
      },
    ]
  }

  private func show() {
    guard wanted, window == nil, let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first else { return }
    let page = UIViewController()
    page.view.backgroundColor = .systemBackground
    if let icon = Self.icon {
      let picture = UIImageView(image: icon)
      picture.layer.cornerRadius = 20
      picture.layer.cornerCurve = .continuous
      picture.clipsToBounds = true
      picture.translatesAutoresizingMaskIntoConstraints = false
      page.view.addSubview(picture)
      NSLayoutConstraint.activate([
        picture.centerXAnchor.constraint(equalTo: page.view.centerXAnchor),
        picture.centerYAnchor.constraint(equalTo: page.view.centerYAnchor),
        picture.widthAnchor.constraint(equalToConstant: 88),
        picture.heightAnchor.constraint(equalToConstant: 88),
      ])
    }
    // A window of its own, above the sheets and the viewer of an attached file. Never the key one: the keyboard and
    // the caret stay where they are.
    let over = UIWindow(windowScene: scene)
    over.windowLevel = .alert + 1
    over.overrideUserInterfaceStyle = scene.windows.first?.overrideUserInterfaceStyle ?? .unspecified
    over.rootViewController = page
    over.isHidden = false
    window = over
  }

  private func hide() {
    window?.isHidden = true
    window = nil
  }

  private static var icon: UIImage? {
    let icons = Bundle.main.infoDictionary?["CFBundleIcons"] as? [String: Any]
    let primary = icons?["CFBundlePrimaryIcon"] as? [String: Any]
    return (primary?["CFBundleIconFiles"] as? [String])?.last.flatMap { UIImage(named: $0) }
  }
}
