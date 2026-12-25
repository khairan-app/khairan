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

struct Answer: Decodable, Sendable {
  var v: Int
  var app: String?
  var told: Told?
  var done: Bool?
  var state: State?
  /// The app of the phone is older, and does not know what it was told.
  var unknown: Bool?
}

/// Sends what the phone does not have, in order, as long as it is near. One at a time.
actor Sender {
  /// Times a piece is sent in one go before the next chance.
  private static let tries = 3
  private let store: Store
  private let asks: Asks
  private let link: Link
  private let app: String
  /// What the phone shows on the wrist, with each of its answers.
  private let told: @Sendable (State) -> Void
  private var busy = false
  private var again = false

  init(store: Store, asks: Asks, link: Link, app: String, told: @escaping @Sendable (State) -> Void = { _ in }) {
    self.told = told
    self.store = store
    self.asks = asks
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
    while let ask = asks.first {
      guard await does(ask) != nil else { return }
      asks.done(ask)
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

  /// Asks the phone to do something. The same ask may be sent again: the phone knows it by its id. `nil`: no answer. One that the
  /// phone does not know has an answer too: it is not said for ever.
  func does(_ ask: Ask) async -> Answer? { await said("do", ask) }

  func hello() async -> Answer? { await said("hello", [String: String]()) }

  private func said(_ ask: String, _ with: some Encodable) async -> Answer? {
    guard link.near, let more = try? JSONEncoder().encode(with), var what = try? JSONSerialization.jsonObject(with: more) as? [String: Any] else { return nil }
    what["v"] = 1
    what["app"] = app
    what["ask"] = ask
    guard let text = try? JSONSerialization.data(withJSONObject: what), let reply = try? await link.ask(text),
      let answer = try? JSONDecoder().decode(Answer.self, from: reply), answer.v == 1
    else { return nil }
    if let state = answer.state { told(state) }
    return answer
  }

  /// Says where the recording is, and takes in what the phone has of it. `nil`: no answer.
  private func say(_ id: String) async -> Told? {
    guard let head = store.recording(id)?.head, let answer = await said("head", ["head": head]) else { return nil }
    // It stays here, and the rest goes on.
    if answer.unknown == true { return Told(id: id, have: [], all: false, secret: false, full: true) }
    guard let told = answer.told, told.id == id else { return nil }
    try? store.told(told)
    return told
  }
}
