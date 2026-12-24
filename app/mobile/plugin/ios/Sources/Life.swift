// The app leaves the screen, and comes back. Its last words take a few seconds, that iOS grants when asked.

import UIKit

@MainActor
final class Life {
  /// Told `false` when the app has left the screen, `true` when it is about to be back.
  var changed: ((Bool) -> Void)?
  private var words = UIBackgroundTaskIdentifier.invalid
  private var watching: [any NSObjectProtocol] = []

  init() {
    let center = NotificationCenter.default
    watching = [
      center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
        MainActor.assumeIsolated { self?.leaves() }
      },
      center.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in
        MainActor.assumeIsolated { self?.changed?(true) }
      },
    ]
  }

  private func leaves() {
    guard let changed else { return }
    slept()
    // iOS stops an app that has not said it is done in time.
    words = UIApplication.shared.beginBackgroundTask(withName: "khairan.sync") { [weak self] in
      MainActor.assumeIsolated { self?.slept() }
    }
    changed(false)
  }

  func slept() {
    guard words != .invalid else { return }
    UIApplication.shared.endBackgroundTask(words)
    words = .invalid
  }
}
