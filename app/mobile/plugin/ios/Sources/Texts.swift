// The recordings the text engine listens to, for the calls of the Rust side.

import Tauri

actor Texts {
  private var all: [Int: any Listens] = [:]
  private var languages: [Int: String] = [:]
  /// Closed, some of them before they were open.
  private var closed: Set<Int> = []

  /// The languages being written.
  var written: [String] { Array(languages.values) }

  func add(_ listening: any Listens, in language: String, as which: Int) async {
    if closed.contains(which) { return await listening.close() }
    all[which] = listening
    languages[which] = language
  }

  func close(_ which: Int) async {
    closed.insert(which)
    languages[which] = nil
    await all.removeValue(forKey: which)?.close()
  }

  private func find(_ which: Int) throws -> any Listens {
    guard let listening = all[which] else { throw TextFailure(errorDescription: "no longer listened to") }
    return listening
  }

  nonisolated func use(_ which: Int, _ invoke: Invoke, _ what: @escaping (any Listens) async throws -> Void) {
    Task {
      do {
        try await what(try await find(which))
        invoke.resolve()
      } catch { invoke.reject(error.localizedDescription) }
    }
  }
}
