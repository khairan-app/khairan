// The app leaves the screen, and comes back. Its last words take a few seconds, that iOS grants when asked.

import UIKit

@MainActor
final class Life {
  /// Told `true` when the app is about to be back. When it has left the screen: `false`, and which time that was, for `slept`.
  var changed: ((Bool, Int) -> Void)?
  /// The time iOS grants, one for each time the app has left and is still speaking: it may leave again before.
  private var words: Set<UIBackgroundTaskIdentifier> = []
  private var watching: [any NSObjectProtocol] = []

  init() {
    let center = NotificationCenter.default
    watching = [
      center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
        MainActor.assumeIsolated { self?.leaves() }
      },
      center.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in
        MainActor.assumeIsolated { self?.changed?(true, 0) }
      },
    ]
  }

  private func leaves() {
    guard let changed else { return }
    var mine = UIBackgroundTaskIdentifier.invalid
    // iOS stops an app that has not said it is done in time.
    mine = UIApplication.shared.beginBackgroundTask(withName: "khairan.sync") { [weak self] in
      MainActor.assumeIsolated { self?.slept(mine.rawValue) }
    }
    if mine != .invalid { words.insert(mine) }
    changed(false, mine.rawValue)
  }

  /// The last words of the time `which` are said.
  func slept(_ which: Int) {
    guard let over = words.remove(UIBackgroundTaskIdentifier(rawValue: which)) else { return }
    UIApplication.shared.endBackgroundTask(over)
  }
}
