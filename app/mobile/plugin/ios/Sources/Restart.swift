// The microphone started again after the system stopped it, a headset that comes or goes for instance: the sound may not have
// settled yet, so a few tries a moment apart. Of the iPhone and of the Apple Watch, and used from the microphone's queue only.

import Foundation

final class Restart: @unchecked Sendable {
  /// Before each try after the first, which is made at once.
  private static let waits: [TimeInterval] = [0.3, 1, 2]
  private let later: (TimeInterval, @escaping @Sendable () -> Void) -> Void
  private var trying = false
  /// Changes when what waits is to be left.
  private var turn = 0

  init(later: @escaping (TimeInterval, @escaping @Sendable () -> Void) -> Void) {
    self.later = later
  }

  convenience init(on queue: DispatchQueue) {
    self.init { queue.asyncAfter(deadline: .now() + $0, execute: $1) }
  }

  /// `attempt`: whether it started. While it tries, another change changes nothing: the next try hears it, and a new engine
  /// that fails cannot start the count again for ever.
  func begin(_ attempt: @escaping @Sendable () -> Bool, gaveUp: @escaping @Sendable () -> Void) {
    guard !trying else { return }
    trying = true
    next(0, turn, attempt, gaveUp)
  }

  /// The microphone is closed, or opened anew.
  func cancel() {
    trying = false
    turn += 1
  }

  private func next(_ tried: Int, _ mine: Int, _ attempt: @escaping @Sendable () -> Bool, _ gaveUp: @escaping @Sendable () -> Void) {
    guard mine == turn else { return }
    if attempt() {
      trying = false
    } else if tried < Self.waits.count {
      later(Self.waits[tried]) { self.next(tried + 1, mine, attempt, gaveUp) }
    } else {
      trying = false
      gaveUp()
    }
  }
}
