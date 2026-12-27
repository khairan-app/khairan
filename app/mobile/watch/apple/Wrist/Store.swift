// The recordings on the watch: written as they come, sent in pieces, erased once the phone says it has them. The Kotlin twin is
// `Store.kt`: same files, same tests.

import Foundation

/// From an opening of the microphone to a pause or to the end.
struct Stretch: Codable, Equatable {
  /// When it was opened, with the zone of the watch.
  var day: String
  /// Its first piece.
  var piece: Int
  /// Samples that come before the sound in what its pieces give.
  var skip: Int
  /// Samples of the sound; unknown while it goes on.
  var samples: Int?
}

/// What the phone is told of a recording (`docs/contracts.md` §12).
struct Head: Codable, Equatable {
  var v = 1
  var id: String
  var kind: String
  var rev = 1
  var key: String?
  var stretches: [Stretch] = []
  var marks: [Double] = []
  var asides: [[Double?]] = []
  var seconds = 0.0
  var pieces = 0
  var lost: [Int] = []
  var over = false
  var why: String?
}

/// What only the watch needs.
struct Own: Codable, Equatable {
  var title: String
  var place: String?
  /// The meeting became confidential: its title is gone from here.
  var secret = false
  /// What stopped the sound, while it is in pause: `user`, `call`, `killed`.
  var paused: String?
}

struct Told: Codable, Equatable {
  var id: String
  var have: [Int]
  var all: Bool
  var secret: Bool
  var full: Bool
}

struct Piece: Equatable {
  let recording: String
  let n: Int
  let file: URL
}

struct Kept: Equatable {
  var head: Head
  var own: Own

  /// The phone may hear of it: of a question, only once its user sent it.
  var isSaid: Bool { head.over || (head.kind != "question" && !head.stretches.isEmpty) }
}

/// `full`: the phone has no room for them.
struct Waiting: Equatable {
  var seconds = 0.0
  var notes = 0
  var questions = 0
  var full = false

  var any: Bool { seconds > 0 || notes > 0 || questions > 0 }
}

final class Store: @unchecked Sendable {
  let folder: URL
  private let lock = NSLock()
  private var all: [String: Kept] = [:]
  private var full = false
  /// Something changed: what is shown, and what is left to send.
  var changed: @Sendable () -> Void = {}

  /// Reads what is there. A recording that was going on has ended with the app: what it had is kept, in pause if that was
  /// `lately`, so that the user may go on. A question that they had not sent goes to nobody.
  init(folder: URL, lately: (URL) -> Bool = Store.lately) {
    self.folder = folder
    let files = FileManager.default
    try? files.createDirectory(at: folder, withIntermediateDirectories: true, attributes: Store.protection)
    var here = folder
    var out = URLResourceValues()
    out.isExcludedFromBackup = true
    try? here.setResourceValues(out)
    for dir in (try? files.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? [] {
      guard let head: Head = read(dir.appending(path: "head.json")), let own: Own = read(dir.appending(path: "own.json")) else {
        continue
      }
      if head.kind == "question", !head.over {
        try? files.removeItem(at: dir)
        continue
      }
      var kept = Kept(head: head, own: own)
      if !head.over { mend(&kept, dir, lately(dir.appending(path: "head.json"))) }
      all[head.id] = kept
    }
  }

  private static var protection: [FileAttributeKey: Any] {
    #if os(macOS)
      [:]
    #else
      [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication]
    #endif
  }

  /// Written whole, or not at all, and read once the watch was unlocked.
  static var whole: Data.WritingOptions {
    #if os(macOS)
      .atomic
    #else
      [.atomic, .completeFileProtectionUntilFirstUserAuthentication]
    #endif
  }

  /// Ten minutes.
  static func lately(_ file: URL) -> Bool {
    let at = (try? FileManager.default.attributesOfItem(atPath: file.path))?[.modificationDate] as? Date
    return at.map { Date().timeIntervalSince($0) < 600 } ?? false
  }

  // MARK: what is there

  var recordings: [Kept] {
    lock.withLock { all.values.sorted { ($0.head.stretches.first?.day ?? "", $0.head.id) < ($1.head.stretches.first?.day ?? "", $1.head.id) } }
  }

  func recording(_ id: String) -> Kept? { lock.withLock { all[id] } }

  /// Seconds of the meetings that are over and not all sent; how many notes and questions.
  var waiting: Waiting {
    let over = recordings.map(\.head).filter(\.over)
    let count = { kind in over.count { $0.kind == kind } }
    let seconds = over.filter { $0.kind == "meeting" }.map(\.seconds).reduce(0, +)
    return Waiting(seconds: seconds, notes: count("note"), questions: count("question"), full: lock.withLock { full })
  }

  private func dir(_ id: String) -> URL { folder.appending(path: id) }

  func part(_ id: String, _ n: Int) -> URL { dir(id).appending(path: "\(n).part") }

  private func file(_ id: String, _ n: Int) -> URL { dir(id).appending(path: "\(n).aac") }

  /// The next piece the phone does not have, in order.
  func next(_ id: String, have: Set<Int>) -> Piece? {
    guard let head = recording(id)?.head else { return nil }
    for n in 0..<head.pieces where !have.contains(n) && !head.lost.contains(n) {
      let file = file(id, n)
      if FileManager.default.fileExists(atPath: file.path) { return Piece(recording: id, n: n, file: file) }
    }
    return nil
  }

  // MARK: what changes

  func begin(id: String = UUID().uuidString.lowercased(), kind: String, key: String?, title: String, place: String?) throws -> String {
    let kept = Kept(head: Head(id: id, kind: kind, key: key), own: Own(title: title, place: place))
    try FileManager.default.createDirectory(at: dir(id), withIntermediateDirectories: true, attributes: Store.protection)
    try save(kept)
    lock.withLock { all[id] = kept }
    return id
  }

  /// Changes what the phone is told, and keeps it.
  func change(_ id: String, _ to: (inout Head, inout Own) -> Void) throws {
    let new: Kept? = lock.withLock {
      guard var kept = all[id] else { return nil }
      let before = kept
      to(&kept.head, &kept.own)
      if kept.head != before.head { kept.head.rev += 1 }
      all[id] = kept
      return kept == before ? nil : kept
    }
    guard let new else { return }
    try save(new)
    changed()
  }

  /// A piece is whole: it may leave.
  func finish(_ id: String, _ n: Int) throws {
    try FileManager.default.moveItem(at: part(id, n), to: file(id, n))
  }

  /// The phone said what it has: only now is it erased here.
  func told(_ told: Told) throws {
    let new = lock.withLock {
      defer { full = told.full }
      return full != told.full
    }
    if new { changed() }
    guard let kept = recording(told.id) else { return }
    if told.secret && !kept.own.secret {
      try change(told.id) { _, own in
        own.secret = true
        own.title = ""
        own.place = nil
      }
    }
    for n in told.have { try? FileManager.default.removeItem(at: file(told.id, n)) }
    if told.all && kept.head.over {
      try forget(told.id)
      return
    }
    let have = Set(told.have)
    let gone = (0..<kept.head.pieces).filter {
      !have.contains($0) && !kept.head.lost.contains($0) && !FileManager.default.fileExists(atPath: file(told.id, $0).path)
    }
    if !gone.isEmpty { try change(told.id) { head, _ in head.lost += gone } }
  }

  func forget(_ id: String) throws {
    try FileManager.default.removeItem(at: dir(id))
    lock.withLock { all[id] = nil }
    changed()
  }

  // MARK: files

  private func read<T: Decodable>(_ file: URL) -> T? {
    (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode(T.self, from: $0) }
  }

  private func save(_ kept: Kept) throws {
    let to = dir(kept.head.id)
    try JSONEncoder().encode(kept.own).write(to: to.appending(path: "own.json"), options: Store.whole)
    try JSONEncoder().encode(kept.head).write(to: to.appending(path: "head.json"), options: Store.whole)
  }

  /// The app was stopped while it recorded: what it was writing becomes a piece, without the frame that was cut.
  private func mend(_ kept: inout Kept, _ dir: URL, _ lately: Bool) {
    let n = kept.head.pieces
    let (part, whole) = (dir.appending(path: "\(n).part"), dir.appending(path: "\(n).aac"))
    // Finished, and the app was stopped before it could say so.
    if FileManager.default.fileExists(atPath: whole.path) {
      kept.head.pieces += 1
    } else if let bytes = try? Data(contentsOf: part) {
      let good = wholeFrames(bytes)
      if good.frames > 0, (try? bytes.prefix(good.bytes).write(to: whole, options: Store.whole)) != nil { kept.head.pieces += 1 }
    }
    try? FileManager.default.removeItem(at: part)
    if let last = kept.head.stretches.last, last.samples == nil {
      // The pieces that are gone already were whole ones.
      let frames = (last.piece..<kept.head.pieces).map { n in
        (try? Data(contentsOf: dir.appending(path: "\(n).aac"))).map { wholeFrames($0).frames } ?? Recorder.pieceFrames
      }.reduce(0, +)
      let samples = frames * frameSamples - last.skip
      if samples > 0 {
        kept.head.stretches[kept.head.stretches.count - 1].samples = samples
      } else {
        // Nothing of it was heard.
        for n in last.piece..<kept.head.pieces { try? FileManager.default.removeItem(at: dir.appending(path: "\(n).aac")) }
        kept.head.pieces = last.piece
        kept.head.stretches.removeLast()
      }
    }
    kept.head.seconds = Double(kept.head.stretches.compactMap(\.samples).reduce(0, +)) / Double(rate)
    for (i, aside) in kept.head.asides.enumerated() where aside[1] == nil {
      kept.head.asides[i] = [min(aside[0] ?? 0, kept.head.seconds), kept.head.seconds]
    }
    if lately && kept.head.kind == "meeting" && !kept.head.stretches.isEmpty {
      if kept.own.paused == nil { kept.own.paused = "killed" }
    } else {
      kept.head.over = true
      kept.head.why = "killed"
      kept.own.paused = nil
    }
    kept.head.rev += 1
    try? save(kept)
  }
}
