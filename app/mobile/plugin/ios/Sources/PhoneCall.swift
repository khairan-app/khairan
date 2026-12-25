// Whether a call is going on, on the phone or in an app that shows its calls as the phone's.

import CallKit

enum PhoneCall {
  private static let calls = CXCallObserver()

  static var isOn: Bool { calls.calls.contains { !$0.hasEnded } }
}
