// A call or the assistant gives the microphone back. Nothing opens it again but the user, who is told of it (`outside.rs`). iOS
// promises neither to say so nor to leave the app running until then.

import AVFoundation
import CallKit
import UIKit

final class Interruption: NSObject, CXCallObserverDelegate {
  /// Told once for each time the microphone was taken.
  var over: (() -> Void)?
  // All that follows is of the main thread.
  private var by: MicrophoneLost?
  /// How many times that changed.
  private var turn = 0
  private var watching: [any NSObjectProtocol] = []
  /// Half a minute that iOS leaves to an app that hears nothing any more: the assistant, an alarm or a short call is over by then.
  private var time = UIBackgroundTaskIdentifier.invalid

  override init() {
    super.init()
    PhoneCall.calls.setDelegate(self, queue: .main)
  }

  func begins(_ by: MicrophoneLost) {
    DispatchQueue.main.async {
      self.forgets()
      // Nothing took it: it stopped by itself.
      guard by != .microphone else { return }
      self.by = by
      self.stays()
      let center = NotificationCenter.default
      self.watching = [
        center.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] note in
          guard note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt == AVAudioSession.InterruptionType.ended.rawValue else { return }
          self?.ends()
        },
        // iOS froze the app during the call, and said nothing since.
        center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in self?.looks() },
      ]
    }
  }

  /// The microphone is opened again, or does not matter any more.
  func forget() {
    DispatchQueue.main.async { self.forgets() }
  }

  func callObserver(_ observer: CXCallObserver, callChanged call: CXCall) { looks() }

  /// The phone says by itself whether a call goes on. Nothing says it of another app.
  private func looks() {
    if by == .call, !PhoneCall.isOn { ends() }
  }

  /// Told a second later: the app has heard by then that it is paused, and the user no longer hears the call.
  private func ends() {
    guard by != nil else { return }
    forgets()
    stays()
    let mine = turn
    DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
      guard self.turn == mine else { return }
      self.over?()
      DispatchQueue.main.asyncAfter(deadline: .now() + 5) { if self.turn == mine { self.leaves() } }
    }
  }

  private func forgets() {
    by = nil
    turn += 1
    watching.forEach(NotificationCenter.default.removeObserver)
    watching = []
    leaves()
  }

  private func stays() {
    time = UIApplication.shared.beginBackgroundTask(withName: "khairan.call") { [weak self] in self?.leaves() }
  }

  private func leaves() {
    guard time != .invalid else { return }
    UIApplication.shared.endBackgroundTask(time)
    time = .invalid
  }
}
