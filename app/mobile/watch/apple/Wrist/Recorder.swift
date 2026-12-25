// One recording, from « Démarrer » to « Arrêter »: the sound goes to the disk as it comes, in pieces of about a minute. The
// Kotlin twin is `Recorder.kt`.

import Foundation

final class Recorder: @unchecked Sendable {
  /// A minute, in whole frames.
  static let pieceFrames = 938
  /// The sound is safe from a battery that dies every five seconds.
  private static let flushFrames = 78

  let id: String
  private let store: Store
  private let clock: () -> String
  private let encoder: () throws -> FrameMaker
  private let perPiece: Int
  private var frames: FrameMaker?
  private var piece: (n: Int, file: FileHandle, frames: Int)?
  /// Samples of the stretch under way, and of those before.
  private var samples = 0
  private var before = 0
  /// The microphone writes while the user marks.
  private let lock = NSRecursiveLock()

  init(
    store: Store, id: String, clock: @escaping () -> String = Recorder.now, perPiece: Int = Recorder.pieceFrames,
    encoder: @escaping () throws -> FrameMaker = { try SystemFrames() }
  ) {
    self.store = store
    self.id = id
    self.clock = clock
    self.encoder = encoder
    self.perPiece = perPiece
    before = store.recording(id)?.head.stretches.compactMap(\.samples).reduce(0, +) ?? 0
  }

  static func now() -> String {
    let at = ISO8601DateFormatter()
    at.timeZone = .current
    return at.string(from: Date())
  }

  var seconds: Double { lock.withLock { Double(before + samples) / Double(rate) } }

  /// The microphone is open, for the first time or after a pause.
  func open() throws {
    try lock.withLock {
      let made = try encoder()
      frames = made
      samples = 0
      try store.change(id) { head, own in
        head.stretches.append(Stretch(day: clock(), piece: head.pieces, skip: made.skip))
        own.paused = nil
      }
    }
  }

  func add(_ sound: [Int16]) throws {
    try lock.withLock {
      guard let frames else { return }
      try write(frames.add(sound))
      samples += sound.count
    }
  }

  /// The microphone is closed: by the user, by a call. What it heard is a piece.
  func pause(_ why: String) throws {
    try lock.withLock {
      try close()
      try store.change(id) { _, own in own.paused = why }
    }
  }

  /// A moment the user marks.
  func mark() throws {
    try lock.withLock {
      let at = seconds
      try store.change(id) { head, _ in head.marks.append(at) }
    }
  }

  func aside(_ on: Bool) throws {
    try lock.withLock {
      let at = seconds
      try store.change(id) { head, _ in
        let open = head.asides.last.map { $0[1] == nil } ?? false
        if on && !open { head.asides.append([at, nil]) }
        if !on && open { head.asides[head.asides.count - 1][1] = at }
      }
    }
  }

  /// `why`: `user`, `battery`, `space`.
  func stop(_ why: String) throws {
    try lock.withLock {
      try close()
      try store.change(id) { head, own in
        if let last = head.asides.indices.last, head.asides[last][1] == nil { head.asides[last][1] = head.seconds }
        head.over = true
        head.why = why
        own.paused = nil
      }
    }
  }

  private func close() throws {
    guard let ending = frames else { return }
    frames = nil
    // A disk that is full may refuse the last frames: what is written stays. A microphone that did not open leaves nothing.
    let written = Result { if samples > 0 { try write(ending.finish()) } }
    try finish()
    let (all, total) = (samples, seconds)
    before += samples
    samples = 0
    try store.change(id) { head, _ in
      if let last = head.stretches.indices.last {
        if head.stretches[last].piece == head.pieces { head.stretches.remove(at: last) } else { head.stretches[last].samples = all }
      }
      head.seconds = total
    }
    try written.get()
  }

  private func write(_ new: [Data]) throws {
    for frame in new {
      var to = try piece ?? next()
      try to.file.write(contentsOf: frame)
      to.frames += 1
      if to.frames % Recorder.flushFrames == 0 { try to.file.synchronize() }
      piece = to
      if to.frames == perPiece { try finish() }
    }
  }

  private func next() throws -> (n: Int, file: FileHandle, frames: Int) {
    let n = store.recording(id)?.head.pieces ?? 0
    let part = store.part(id, n)
    try Data().write(to: part)
    return (n, try FileHandle(forWritingTo: part), 0)
  }

  private func finish() throws {
    guard let done = piece else { return }
    piece = nil
    try done.file.synchronize()
    try done.file.close()
    try store.finish(id, done.n)
    let total = seconds
    try store.change(id) { head, _ in
      head.pieces = done.n + 1
      head.seconds = total
    }
  }
}
