// What was touched while the phone was away, and is said when it is back. The Kotlin twin is `Asks.kt`.

import Foundation

/// Something the phone is asked to do.
struct Ask: Codable, Equatable, Sendable {
  var id = UUID().uuidString.lowercased()
  var what: String
  var key: String?
  var at: String?
  var on: Bool?
  var action: Int?
  var done: Bool?
  /// One of the questions the watch proposes: `five`, `open`.
  var proposed: String?
  /// The one whose answer was shown.
  var question: String?

  enum CodingKeys: String, CodingKey {
    case id, key, at, on, action, done, question
    case what = "do"
    case proposed = "what"
  }
}

final class Asks: @unchecked Sendable {
  private let file: URL
  private let lock = NSLock()
  private var all: [Ask] = []

  init(_ file: URL) {
    self.file = file
    all = (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode([Ask].self, from: $0) } ?? []
  }

  var first: Ask? { lock.withLock { all.first } }

  /// The marks that wait: they are kept, whatever comes.
  var marks: Int { lock.withLock { all.count { $0.what == "mark" } } }

  func add(_ ask: Ask) {
    lock.withLock {
      // Only the last word on an action counts.
      if ask.what == "tick" { all.removeAll { $0.what == "tick" && $0.action == ask.action } }
      all.append(ask)
      save()
    }
  }

  func done(_ ask: Ask) {
    lock.withLock {
      all.removeAll { $0.id == ask.id }
      save()
    }
  }

  /// What was ticked, or no longer, and the phone does not know.
  var ticks: [Int: Bool] {
    lock.withLock { all.filter { $0.what == "tick" }.reduce(into: [:]) { ticks, ask in if let action = ask.action { ticks[action] = ask.done } } }
  }

  private func save() { try? JSONEncoder().encode(all).write(to: file, options: Store.whole) }
}
