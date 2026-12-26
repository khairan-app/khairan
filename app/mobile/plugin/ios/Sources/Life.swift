// The app leaves the screen, and comes back. Its last words take a few seconds, that iOS grants when asked.

import UIKit

@MainActor
final class Life {
  /// Told `true` when the app is about to be back. When it has left the screen: `false`, and which time that was, for `slept`.
  private var changed: ((Bool, Int) -> Void)?
  /// The time iOS grants, one for each time the app has left and is still speaking: it may leave again before.
  private var words: Set<UIBackgroundTaskIdentifier> = []
  private var watching: [any NSObjectProtocol] = []
  private var away = false

  init() {
    func on(_ name: Notification.Name, _ then: @escaping @MainActor @Sendable (Life) -> Void) {
      watching.append(
        NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
          MainActor.assumeIsolated { if let self { then(self) } }
        })
    }
    on(UIApplication.didEnterBackgroundNotification) { $0.leaves() }
    on(UIApplication.willEnterForegroundNotification) { $0.returns() }
    // The only one of an app that was still opening when it was asked where it stands.
    on(UIApplication.didBecomeActiveNotification) { $0.returns() }
  }

  /// `changed` is told from now on, and at once of an app that is not on the screen: iOS also starts it there, for a watch.
  func follow(_ changed: @escaping (Bool, Int) -> Void) {
    self.changed = changed
    if UIApplication.shared.applicationState == .background { leaves() }
  }

  private func returns() {
    guard away else { return }
    away = false
    changed?(true, 0)
  }

  private func leaves() {
    guard let changed else { return }
    away = true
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
