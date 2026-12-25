// The user's iPhone, over Watch Connectivity: from one device to the other, no server between them. Nothing is left with the system to
// be sent later: what the iPhone does not have stays here, and leaves when it is beside the watch.

import Foundation
import WatchConnectivity

final class PhoneLink: NSObject, Link, WCSessionDelegate, @unchecked Sendable {
  private struct Away: Error {}
  private let lock = NSLock()
  private var leaving: [WCSessionFileTransfer: CheckedContinuation<Void, Error>] = [:]
  private var wrist: Wrist?
  private var back: @MainActor () -> Void = {}

  @MainActor func follow(_ wrist: Wrist, back: @escaping @MainActor () -> Void) {
    (self.wrist, self.back) = (wrist, back)
    WCSession.default.delegate = self
    WCSession.default.activate()
  }

  var near: Bool { WCSession.default.activationState == .activated && WCSession.default.isReachable }

  func ask(_ text: Data) async throws -> Data {
    guard near else { throw Away() }
    return try await withCheckedThrowingContinuation { answer in
      WCSession.default.sendMessageData(text) { answer.resume(returning: $0) } errorHandler: { answer.resume(throwing: $0) }
    }
  }

  func send(_ file: URL, _ text: Data) async throws {
    guard near else { throw Away() }
    try await withCheckedThrowingContinuation { (answer: CheckedContinuation<Void, Error>) in
      lock.withLock {
        let transfer = WCSession.default.transferFile(file, metadata: ["about": String(decoding: text, as: UTF8.self)])
        leaving[transfer] = answer
      }
    }
  }

  // MARK: WCSessionDelegate

  func session(_ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?) {
    // Of an app that was stopped: they are sent again, from the start.
    for transfer in session.outstandingFileTransfers { transfer.cancel() }
    said(session.receivedApplicationContext)
    comes()
  }

  func session(_ session: WCSession, didFinish transfer: WCSessionFileTransfer, error: Error?) {
    guard let answer = lock.withLock({ leaving.removeValue(forKey: transfer) }) else { return }
    if let error { answer.resume(throwing: error) } else { answer.resume() }
  }

  func sessionReachabilityDidChange(_ session: WCSession) {
    if session.isReachable { return comes() }
    let left = lock.withLock {
      defer { leaving = [:] }
      return leaving
    }
    for (transfer, answer) in left {
      transfer.cancel()
      answer.resume(throwing: Away())
    }
    comes()
  }

  func session(_ session: WCSession, didReceiveMessageData data: Data) { wrist?.told(data) }

  func session(_ session: WCSession, didReceiveApplicationContext context: [String: Any]) { said(context) }

  private func said(_ context: [String: Any]) {
    if let state = context["state"] as? String { wrist?.told(Data(state.utf8)) }
  }

  private func comes() { Task { @MainActor in back() } }
}
