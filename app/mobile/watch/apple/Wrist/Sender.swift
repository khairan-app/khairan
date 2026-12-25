// The way to the phone. Everything may be said twice: a link that drops in the middle is the usual case. The Kotlin twin is
// `Sender.kt`.

import CryptoKit
import Foundation

/// The phone, whatever carries it there.
protocol Link: AnyObject, Sendable {
  /// It is beside the watch, now. Nothing leaves otherwise.
  var near: Bool { get }
  func ask(_ text: Data) async throws -> Data
  /// Returns once the file has left.
  func send(_ file: URL, _ text: Data) async throws
}

struct Answer: Decodable {
  var app: String?
  var told: Told?
}

/// Sends what the phone does not have, in order, as long as it is near. One at a time.
actor Sender {
  /// Times a piece is sent in one go before the next chance.
  private static let tries = 3
  private let store: Store
  private let link: Link
  private let app: String
  private var busy = false
  private var again = false

  init(store: Store, link: Link, app: String) {
    self.store = store
    self.link = link
    self.app = app
  }

  /// Everything that can leave now has left when it returns, or the link dropped. Asked meanwhile, it looks again.
  func pass() async {
    if busy {
      again = true
      return
    }
    busy = true
    repeat {
      again = false
      await once()
    } while again
    busy = false
  }

  private func once() async {
    // What became confidential is known first, whatever is left to send.
    var told: [String: Told] = [:]
    for kept in store.recordings where !kept.head.stretches.isEmpty || kept.head.over {
      guard let answer = await say(kept.head.id) else { return }
      told[kept.head.id] = answer
    }
    for kept in store.recordings {
      guard var now = told[kept.head.id] else { continue }
      var failed = 0
      while !now.full, let piece = store.next(kept.head.id, have: Set(now.have)) {
        guard link.near, let bytes = try? Data(contentsOf: piece.file) else { return }
        let sum = SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
        let about: [String: Any] = ["v": 1, "id": piece.recording, "n": piece.n, "bytes": bytes.count, "sum": sum]
        guard let text = try? JSONSerialization.data(withJSONObject: about) else { return }
        do { try await link.send(piece.file, text) } catch { return }
        guard let answer = await say(kept.head.id) else { return }
        now = answer
        // Lost or damaged on its way.
        failed = now.have.contains(piece.n) ? 0 : failed + 1
        if failed == Sender.tries { return }
      }
    }
  }

  /// Says where the recording is, and takes in what the phone has of it.
  private func say(_ id: String) async -> Told? {
    guard link.near, let head = store.recording(id)?.head, let head = try? JSONEncoder().encode(head),
      let head = try? JSONSerialization.jsonObject(with: head),
      let text = try? JSONSerialization.data(withJSONObject: ["v": 1, "app": app, "ask": "head", "head": head]),
      let reply = try? await link.ask(text), let told = (try? JSONDecoder().decode(Answer.self, from: reply))?.told, told.id == id
    else { return nil }
    try? store.told(told)
    return told
  }
}
