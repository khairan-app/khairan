// The user's Apple Watch, over Watch Connectivity: from one device to the other, no server between them. Every word is read and
// chosen in Rust (`wrist.rs`). The system starts the app in the background for what the watch says.

import Foundation
import Tauri
import WatchConnectivity

struct WristToldArgs: Decodable {
  let text: String
  let face: String
}

struct WristAnswerArgs: Decodable {
  let which: Int
  let text: String?
}

struct WatchAnswer: Encodable {
  struct Watch: Encodable {
    /// The system gives no name.
    let name: String?
    let app: Bool
    let near: Bool
  }
  let watch: Watch?
}

private struct Said: Encodable {
  let which: Int
  let text: String
  let file: String?
}

final class Wrist: NSObject, WCSessionDelegate {
  private let queue = DispatchQueue(label: "khairan.wrist")
  private var channel: Channel?
  /// Said before the Rust side was there: the watch started the app.
  private var early: [Said] = []
  private var answers: [Int: (Data) -> Void] = [:]
  private var last = 0

  override init() {
    super.init()
    guard WCSession.isSupported() else { return }
    // Before the end of the launch: the system gives what the watch said to a session that is there.
    WCSession.default.delegate = self
    WCSession.default.activate()
  }

  func watch(_ channel: Channel) {
    queue.async {
      self.channel = channel
      for said in self.early { try? channel.send(said) }
      self.early = []
    }
  }

  private func say(_ text: String, _ file: String?, _ answer: ((Data) -> Void)?) {
    queue.async {
      self.last += 1
      if let answer { self.answers[self.last] = answer }
      let said = Said(which: self.last, text: text, file: file)
      if let channel = self.channel { try? channel.send(said) } else { self.early.append(said) }
    }
  }

  func answer(_ which: Int, _ text: String?) {
    queue.async { self.answers.removeValue(forKey: which)?(Data((text ?? "").utf8)) }
  }

  /// What the watch shows changed. With its app off the screen, nothing is left with the system to be handed over later but `face`:
  /// what `face()` in `wrist.rs` lets through. Nothing in it, nothing is left.
  func tell(_ state: String, _ face: String) {
    let session = WCSession.default
    guard WCSession.isSupported(), session.activationState == .activated, session.isWatchAppInstalled else { return }
    if session.isReachable { session.sendMessageData(Data(state.utf8), replyHandler: nil) }
    try? session.updateApplicationContext(face == "{}" ? [:] : ["face": face])
  }

  func now() -> WatchAnswer {
    let session = WCSession.default
    guard WCSession.isSupported(), session.activationState == .activated, session.isPaired else { return WatchAnswer(watch: nil) }
    return WatchAnswer(watch: .init(name: nil, app: session.isWatchAppInstalled, near: session.isReachable))
  }

  // MARK: WCSessionDelegate

  func session(_ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?) {}
  func sessionDidBecomeInactive(_ session: WCSession) {}
  /// The user took another watch.
  func sessionDidDeactivate(_ session: WCSession) { session.activate() }

  func session(_ session: WCSession, didReceiveMessageData data: Data, replyHandler: @escaping (Data) -> Void) {
    say(String(decoding: data, as: UTF8.self), nil, replyHandler)
  }

  /// A piece of sound. The system erases its file as soon as this returns.
  func session(_ session: WCSession, didReceive file: WCSessionFile) {
    guard let text = file.metadata?["about"] as? String else { return }
    let kept = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
    do {
      try FileManager.default.moveItem(at: file.fileURL, to: kept)
      say(text, kept.path, nil)
    } catch {
      // The watch sends it again.
    }
  }
}
