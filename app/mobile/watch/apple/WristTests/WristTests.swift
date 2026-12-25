// What a watch records and sends, whatever happens on its way. A made-up sound, never a microphone. The Kotlin twin is
// `WristTest.kt`.

import CryptoKit
import Foundation
import Testing

@testable import Wrist

/// A sound that never repeats: each frame is its own.
private func sound(_ count: Int, from start: Int = 0) -> [Int16] {
  (start..<start + count).map { i in
    let t = Double(i) / Double(rate)
    return Int16(12_000 * sin(2 * .pi * (200 * t + 15 * t * t)))
  }
}

private func folder() -> URL {
  FileManager.default.temporaryDirectory.appending(path: "wrist-\(UUID().uuidString)")
}

private func store(_ folder: URL, lately: Bool = true) -> Store { Store(folder: folder, lately: { _ in lately }) }

private func asks() -> Asks { Asks(folder()) }

private let day = "2026-12-25T14:05:00+01:00"

private func recorder(_ store: Store, kind: String = "meeting", perPiece: Int = 10) throws -> Recorder {
  let id = try store.begin(kind: kind, key: "meeting:cygne", title: "Point Cygne", place: "Salle Pléiade")
  return Recorder(store: store, id: id, clock: { day }, perPiece: perPiece, encoder: { Plain() })
}

/// Frames that say which samples they hold, whole: what is lost or heard twice shows. Like the system's own, they come a little
/// late, and give silence before the sound.
private final class Plain: FrameMaker {
  let skip = 2112
  private var waiting = [Int16](repeating: 0, count: 2112)

  func add(_ samples: [Int16]) -> [Data] {
    waiting += samples
    return take(leaving: 1_000)
  }

  func finish() -> [Data] {
    waiting += [Int16](repeating: 0, count: (frameSamples - waiting.count % frameSamples) % frameSamples)
    return take(leaving: 0)
  }

  private func take(leaving: Int) -> [Data] {
    var frames: [Data] = []
    while waiting.count >= frameSamples + leaving {
      frames.append(adts(frameSamples * 2) + waiting.prefix(frameSamples).withUnsafeBytes { Data($0) })
      waiting.removeFirst(frameSamples)
    }
    return frames
  }
}

/// As a microphone gives it: a tenth of a second at a time.
private func hear(_ to: Recorder, _ samples: [Int16]) throws {
  for at in stride(from: 0, to: samples.count, by: 1_600) { try to.add(Array(samples[at..<min(at + 1_600, samples.count)])) }
}

/// The phone, on the other side of a link that does as it is told.
private final class Phone: Link, @unchecked Sendable {
  enum Way { case well, lost, damaged, drops }

  var near = true
  var secret = false
  var full = false
  /// How the next pieces travel; well, once it is empty.
  var ways: [Way] = []
  /// The answers that never come back.
  var deaf = 0
  private(set) var heads: [String: Head] = [:]
  private(set) var pieces: [String: [Int: Data]] = [:]
  private(set) var sent: [Int] = []
  private(set) var asked = 0

  func ask(_ text: Data) throws -> Data {
    struct Ask: Decodable {
      let ask: String
      let head: Head
    }
    asked += 1
    let head = try JSONDecoder().decode(Ask.self, from: text).head
    if (heads[head.id]?.rev ?? 0) < head.rev { heads[head.id] = head }
    let have = pieces[head.id].map { $0.keys.sorted() } ?? []
    if deaf > 0 {
      deaf -= 1
      throw SoundError.encoder
    }
    let known = heads[head.id]!
    let all = known.over && (0..<known.pieces).allSatisfy { have.contains($0) || known.lost.contains($0) }
    let told: [String: Any] = ["v": 1, "id": head.id, "have": have, "all": all, "secret": secret, "full": full]
    return try JSONSerialization.data(withJSONObject: ["v": 1, "app": "2.0.0", "told": told])
  }

  func send(_ file: URL, _ text: Data) throws {
    let about = try JSONSerialization.jsonObject(with: text) as! [String: Any]
    let (id, n) = (about["id"] as! String, about["n"] as! Int)
    sent.append(n)
    var bytes = try Data(contentsOf: file)
    switch ways.isEmpty ? .well : ways.removeFirst() {
    case .well: break
    case .lost: return
    case .damaged: bytes[bytes.count / 2] ^= 1
    case .drops:
      near = false
      throw SoundError.encoder
    }
    let sum = SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
    if sum == about["sum"] as! String, bytes.count == about["bytes"] as! Int { pieces[id, default: [:]][n] = bytes }
  }

  func whole(_ id: String) -> Data { (pieces[id] ?? [:]).sorted { $0.key < $1.key }.map(\.value).reduce(Data(), +) }
}

/// The frames of one go, without any piece.
private func inOneGo(_ samples: [Int16]) -> Data {
  let frames = Plain()
  return (frames.add(samples) + frames.finish()).reduce(Data(), +)
}

private func files(_ store: Store, _ id: String) -> [String] {
  ((try? FileManager.default.contentsOfDirectory(atPath: store.folder.appending(path: id).path)) ?? []).filter { !$0.hasSuffix("json") }.sorted()
}

@Test func theSoundOfThreePiecesOneOfThemLostIsThatOfOneGo() async throws {
  let (phone, all) = (Phone(), sound(28_000))
  let store = store(folder())
  let rec = try recorder(store)
  let sender = Sender(store: store, asks: asks(), link: phone, app: "2.0.0")
  try rec.open()
  try hear(rec, Array(all[..<16_000]))
  #expect(files(store, rec.id) == ["0.aac", "1.part"], "a piece is whole every ten frames here")
  phone.ways = [.lost]
  await sender.pass()
  #expect(phone.sent == [0, 0], "lost, and sent again")
  #expect(files(store, rec.id) == ["1.part"], "erased once the phone has it")
  try rec.mark()
  try hear(rec, Array(all[16_000...]))
  try rec.stop("user")
  await sender.pass()
  let head = try #require(phone.heads[rec.id])
  #expect(head.pieces == 3 && head.over && head.why == "user" && head.seconds == 1.75 && head.marks == [1])
  #expect(head.stretches == [Stretch(day: day, piece: 0, skip: 2112, samples: 28_000)])
  #expect(phone.whole(rec.id) == (inOneGo(all)), "nothing lost nor heard twice")
  #expect(store.recordings.isEmpty && files(store, rec.id).isEmpty)
}

@Test func aPieceDamagedOnItsWayStaysOnTheWatchUntilItIsWell() async throws {
  let phone = Phone()
  let store = store(folder())
  let rec = try recorder(store)
  try rec.open()
  try hear(rec, sound(5_000))
  try rec.stop("user")
  phone.ways = [.damaged, .damaged, .damaged]
  let sender = Sender(store: store, asks: asks(), link: phone, app: "2.0.0")
  await sender.pass()
  #expect(phone.sent == [0, 0, 0], "not for ever")
  #expect(files(store, rec.id) == ["0.aac"])
  await sender.pass()
  #expect(phone.whole(rec.id) == (inOneGo(sound(5_000))) && store.recordings.isEmpty)
}

@Test func nothingLeavesWithoutThePhoneAndAllOfItOnceItIsBack() async throws {
  let phone = Phone()
  phone.near = false
  let store = store(folder())
  let rec = try recorder(store)
  let sender = Sender(store: store, asks: asks(), link: phone, app: "2.0.0")
  try rec.open()
  try hear(rec, sound(40_000))
  try rec.stop("user")
  await sender.pass()
  #expect(phone.asked == 0 && phone.sent.isEmpty)
  #expect(store.waiting.seconds == 2.5 && store.waiting.notes == 0)
  // Back, away in the middle, back.
  phone.near = true
  phone.ways = [.well, .drops]
  await sender.pass()
  #expect(phone.sent == [0, 1] && files(store, rec.id) == ["1.aac", "2.aac", "3.aac", "4.aac"])
  phone.near = true
  // The answer is lost once: it is asked for again.
  phone.deaf = 1
  await sender.pass()
  await sender.pass()
  #expect(phone.whole(rec.id) == (inOneGo(sound(40_000))) && store.recordings.isEmpty)
}

@Test func anAppStoppedWhileItRecordsKeepsAllButTheLastFrames() async throws {
  let (at, phone) = (folder(), Phone())
  let id: String
  do {
    let rec = try recorder(store(at))
    id = rec.id
    try rec.open()
    try hear(rec, sound(24_000))
    try rec.aside(true)
    // In the middle of a frame.
    let part = try FileHandle(forWritingTo: at.appending(path: "\(id)/2.part"))
    try part.seekToEnd()
    try part.write(contentsOf: adts(200) + Data(count: 50))
  }
  let again = store(at)
  let kept = try #require(again.recording(id))
  // 2112 samples come before the sound.
  let samples = 24 * 1024 - 2112
  #expect(kept.head.pieces == 3 && !kept.head.over && kept.own.paused == "killed")
  #expect(kept.head.stretches[0].samples == samples, "\(kept.head)")
  #expect(kept.head.seconds == Double(samples) / 16_000)
  #expect(kept.head.asides == [[kept.head.seconds, kept.head.seconds]])
  // The user goes on, then stops.
  let rec = Recorder(store: again, id: id, clock: { "2026-12-25T14:06:00+01:00" }, perPiece: 10, encoder: { Plain() })
  try rec.open()
  #expect(again.recording(id)?.own.paused == nil)
  try hear(rec, sound(3_000))
  try rec.mark()
  try rec.stop("user")
  await Sender(store: again, asks: asks(), link: phone, app: "2.0.0").pass()
  let head = try #require(phone.heads[id])
  #expect(head.stretches.map(\.piece) == [0, 3] && head.stretches.map(\.samples) == [samples, 3_000])
  #expect(head.marks == [Double(samples + 3_000) / 16_000])
  let all = phone.whole(id)
  #expect(all.starts(with: inOneGo(sound(24_000)).prefix(all.count / 2)))
  #expect(again.recordings.isEmpty)
}

@Test func aRecordingLeftForLongIsOverWhenTheAppComesBack() throws {
  let at = folder()
  let rec = try recorder(store(at))
  try rec.open()
  try hear(rec, sound(5_000))
  try rec.pause("call")
  let kept = try #require(store(at, lately: false).recording(rec.id))
  #expect(kept.head.over && kept.head.why == "killed" && kept.own.paused == nil && kept.head.pieces == 1)
  // Read again, it says the same.
  #expect(store(at).recording(rec.id) == kept)
}

@Test func anAppStoppedBeforeTheFirstFrameLeavesNothing() async throws {
  let (at, phone) = (folder(), Phone())
  let rec = try recorder(store(at))
  try rec.open()
  try hear(rec, sound(800))
  let again = store(at)
  let kept = try #require(again.recording(rec.id))
  #expect(kept.head.over && kept.head.stretches.isEmpty)
  await Sender(store: again, asks: asks(), link: phone, app: "2.0.0").pass()
  #expect(again.recordings.isEmpty)
}

@Test func aPauseClosesAPieceAndTheTimeIsTheTimeRecorded() throws {
  let store = store(folder())
  let rec = try recorder(store)
  try rec.open()
  try hear(rec, sound(8_000))
  try rec.pause("call")
  #expect(store.recording(rec.id)?.own.paused == "call" && files(store, rec.id) == ["0.aac"])
  // What still comes from a microphone that is closing is not of the recording.
  try rec.add(sound(1_600))
  #expect(rec.seconds == 0.5)
  try rec.open()
  try rec.aside(true)
  try hear(rec, sound(16_000))
  try rec.aside(false)
  try rec.aside(false)
  #expect(rec.seconds == 1.5 && store.recording(rec.id)?.head.asides == [[0.5, 1.5]])
  try rec.aside(true)
  try rec.stop("battery")
  let head = try #require(store.recording(rec.id)?.head)
  #expect(head.stretches.map(\.samples) == [8_000, 16_000] && head.asides == [[0.5, 1.5], [1.5, 1.5]] && head.why == "battery")
}

@Test func whatBecameConfidentialLeavesTheWatchBeforeAnythingElse() async throws {
  let phone = Phone()
  let store = store(folder())
  let rec = try recorder(store)
  try rec.open()
  try hear(rec, sound(12_000))
  phone.secret = true
  phone.ways = [.drops]
  await Sender(store: store, asks: asks(), link: phone, app: "2.0.0").pass()
  let own = try #require(store.recording(rec.id)?.own)
  #expect(own.secret && own.title.isEmpty && own.place == nil)
  let kept = try String(contentsOf: store.folder.appending(path: "\(rec.id)/own.json"), encoding: .utf8)
  #expect(!kept.contains("Cygne") && !kept.contains("Pléiade"))
}

@Test func aPhoneWithoutRoomIsNotSentMore() async throws {
  let phone = Phone()
  phone.full = true
  let store = store(folder())
  let rec = try recorder(store)
  try rec.open()
  try hear(rec, sound(12_000))
  await Sender(store: store, asks: asks(), link: phone, app: "2.0.0").pass()
  #expect(phone.sent.isEmpty && files(store, rec.id).contains("0.aac") && store.waiting.full)
  phone.full = false
  await Sender(store: store, asks: asks(), link: phone, app: "2.0.0").pass()
  #expect(!phone.sent.isEmpty && !store.waiting.full)
}

@Test func aPieceThatIsGoneFromTheWatchIsSaidToBe() async throws {
  let phone = Phone()
  let store = store(folder())
  let rec = try recorder(store)
  try rec.open()
  try hear(rec, sound(24_000))
  try rec.stop("user")
  try FileManager.default.removeItem(at: store.folder.appending(path: "\(rec.id)/1.aac"))
  let sender = Sender(store: store, asks: asks(), link: phone, app: "2.0.0")
  await sender.pass()
  await sender.pass()
  #expect(phone.heads[rec.id]?.lost == [1] && store.recordings.isEmpty)
}

@Test func theSystemsOwnEncoderGivesWholeFramesForAllItHeard() throws {
  let frames = try SystemFrames()
  var all = Data()
  for at in stride(from: 0, to: 28_000, by: 1_600) {
    all += try frames.add(Array(sound(28_000)[at..<min(at + 1_600, 28_000)])).reduce(Data(), +)
  }
  all += try frames.finish().reduce(Data(), +)
  #expect(wholeFrames(all).bytes == all.count && frames.skip == 2112)
  #expect(wholeFrames(all).frames == (28_000 + 2112 + 1023) / 1024)
}
