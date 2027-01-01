// What each button of the watch does, the phone near or far. The Kotlin twin is `WatchTest.kt`.

import Foundation
import Testing

@testable import Wrist

/// A microphone that hears what it is given.
private final class Given: Ear, @unchecked Sendable {
  var answer = "open"
  var opened = 0
  var hear: (([Int16]) -> Void)?
  var lost: (String) -> Void = { _ in }

  func open(hear: @escaping @Sendable ([Int16]) -> Void, lost: @escaping @Sendable (String) -> Void) -> String {
    if answer == "open" {
      opened += 1
      (self.hear, self.lost) = (hear, lost)
    }
    return answer
  }

  func close() { hear = nil }

  func seconds(_ count: Int) { for _ in 0..<count { hear?([Int16](repeating: 3_000, count: rate)) } }
}

/// A phone that writes down what it is asked.
private final class Desk: Link, @unchecked Sendable {
  var near = true
  var asked: [[String: Any]] = []
  var state: State?
  var deaf = 0
  /// Its app is older: this is new to it.
  var unknown: ([String: Any]) -> Bool = { _ in false }
  /// It does what it is asked.
  var does = true
  /// Why no computer has what is asked of an AI.
  var refuses: String?

  func ask(_ text: Data) throws -> Data {
    let ask = try JSONSerialization.jsonObject(with: text) as! [String: Any]
    if deaf > 0 {
      deaf -= 1
      throw SoundError.encoder
    }
    asked.append(ask)
    if unknown(ask) { return try JSONSerialization.data(withJSONObject: ["v": 1, "app": "2.0.0", "unknown": true]) }
    if ask["do"] as? String == "ask", let refuses {
      state?.rev += 1
      state?.asked = [one(ask["id"] as! String, "none", answer: refuses)]
    }
    var reply: [String: Any] = ["v": 1, "app": "9.0.0", "done": does]
    if let state { reply["state"] = try JSONSerialization.jsonObject(with: JSONEncoder().encode(state)) }
    if let head = ask["head"] as? [String: Any] {
      reply["told"] = ["id": head["id"]!, "have": [Int](), "all": false, "secret": false, "full": true]
    }
    return try JSONSerialization.data(withJSONObject: reply)
  }

  func send(_ file: URL, _ text: Data) {}

  var done: [[String: Any]] { asked.filter { $0["ask"] as? String == "do" } }
  var did: [String] { done.map { $0["do"] as! String } }
}

/// No system encoder needed: a frame is the count of its samples.
private final class Silent: FrameMaker {
  let skip = 0
  private var waiting = 0

  func add(_ samples: [Int16]) -> [Data] {
    waiting += samples.count
    defer { waiting %= frameSamples }
    return (0..<waiting / frameSamples).map { _ in adts(8) + Data(count: 8) }
  }

  /// Like the system's own, one comes even when nothing was heard.
  func finish() -> [Data] { [adts(8) + Data(count: 8)] }
}

/// What a test sees of a watch.
private final class Scene: @unchecked Sendable {
  let folder = FileManager.default.temporaryDirectory.appending(path: "watch-\(UUID().uuidString)")
  let ear = Given()
  let desk = Desk()
  var room = 1 << 30
  private let lock = NSLock()
  private var said: [News] = []
  var news: [News] { lock.withLock { said } }

  func wrist() -> Wrist {
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let wrist = Wrist(
      folder: folder, ear: ear, link: desk, app: "2.0.0", free: { self.room }, lately: { _ in true }, now: { Date(timeIntervalSince1970: at) }, encoder: { Silent() })
    wrist.news = { news in self.lock.withLock { self.said.append(news) } }
    return wrist
  }
}

/// 2026-12-25T14:05:00+01:00
private let at = 1_798_203_900.0
private let atelier = Coming(key: "meeting:cygne", start: 0, end: 0, title: "Point Cygne")

private let hublot = "meeting:hublot"

private func live(paused: Bool = false) -> Live {
  Live(key: hublot, title: "Point Hublot", secret: false, paused: paused, recorded: 60, since: Int(at) - 300, aside: false)
}

/// The phone records, and a computer answers what is asked about it.
private func answered(_ rev: Int, near: Bool = true, asked: [Asked] = []) -> State {
  State(rev: rev, live: live(), ask: Answerer(by: "MacBook de Camille", near: near, agreed: true), asked: asked)
}

private func confidential(_ rev: Int) -> State {
  State(rev: rev, live: Live(title: "", secret: true, paused: false, recorded: 60, since: Int(at) - 300, aside: false))
}

private func one(_ id: String, _ state: String, answer: String? = nil) -> Asked {
  Asked(id: id, key: hublot, text: "Qui apporte le plan ?", state: state, answer: answer, more: false)
}

/// What stops by itself does so on a thread of its own.
private func until(isolation: isolated (any Actor)? = #isolation, _ what: () -> Bool) async throws {
  for _ in 0..<4_000 where !what() { try await Task.sleep(for: .milliseconds(5)) }
  #expect(what())
}

@Test func theMicrophoneOpensOnDemarrerAndNotBefore() async throws {
  let scene = Scene()
  let wrist = scene.wrist()
  await wrist.pass()
  #expect(scene.ear.opened == 0)
  #expect(wrist.start(atelier, untitled: "Réunion") == .yes)
  #expect(scene.ear.opened == 1)
  scene.ear.seconds(3)
  let run = try #require(wrist.run)
  #expect(run == Run(own: true, title: "Point Cygne", secret: false, paused: nil, aside: false))
  #expect(wrist.seconds == 3 && !wrist.levels.isEmpty)
  #expect(wrist.start(nil, untitled: "Réunion") == .busy, "one at a time")
  #expect(await wrist.stop(run))
  #expect(wrist.run == nil && wrist.store.waiting.seconds == 3)
  // Touched twice, and the phone records too: its own goes on.
  wrist.told(State(rev: 2, live: live()))
  _ = await wrist.stop(run)
  #expect(scene.desk.did.isEmpty)
}

@Test func aMicrophoneThatDoesNotOpenLeavesNoRecording() {
  let scene = Scene()
  let wrist = scene.wrist()
  for (answer, started) in [("denied", Started.denied), ("call", .busy)] {
    scene.ear.answer = answer
    #expect(wrist.start(nil, untitled: "Réunion") == started)
  }
  scene.room = 1_000
  scene.ear.answer = "open"
  #expect(wrist.start(nil, untitled: "Réunion") == .noRoom)
  #expect(scene.ear.opened == 0 && wrist.store.recordings.isEmpty && wrist.run == nil)
}

@Test func aCallPausesAndOnlyTheUserGoesOn() async throws {
  let scene = Scene()
  let wrist = scene.wrist()
  _ = wrist.start(nil, untitled: "Réunion")
  scene.ear.seconds(2)
  scene.ear.lost("call")
  try await until { !scene.news.isEmpty }
  #expect(scene.news == [.interrupted] && wrist.run?.paused == "call" && scene.ear.opened == 1)
  // Still in the call: it stays in pause.
  scene.ear.answer = "call"
  #expect(await wrist.resume(try #require(wrist.run)) == false)
  #expect(wrist.run?.paused == "call")
  #expect(wrist.store.recordings.first?.head.stretches.count == 1 && wrist.store.recordings.first?.head.pieces == 1, "nothing was heard")
  scene.ear.answer = "open"
  #expect(await wrist.resume(try #require(wrist.run)))
  scene.ear.seconds(1)
  #expect(wrist.run?.paused == nil && wrist.seconds == 3)
}

@Test func aRecordingFoundAfterTheAppWasStoppedWaitsForTheUser() async throws {
  let scene = Scene()
  do {
    let wrist = scene.wrist()
    _ = wrist.start(atelier, untitled: "Réunion")
    scene.ear.seconds(70)
    scene.ear.close()
  }
  let wrist = scene.wrist()
  let run = try #require(wrist.run)
  #expect(run.paused == "killed" && scene.ear.opened == 1)
  _ = wrist.mark(run)
  #expect(await wrist.resume(run))
  scene.ear.seconds(1)
  _ = await wrist.stop(run)
  let head = try #require(wrist.store.recordings.first?.head)
  #expect(head.over && head.stretches.count == 2 && head.marks.count == 1)
}

@Test func anEmptyBatteryAndAFullWatchStopItAndSayWhy() {
  let scene = Scene()
  let wrist = scene.wrist()
  wrist.battery(5, charging: false)
  _ = wrist.start(nil, untitled: "Réunion")
  scene.ear.seconds(1)
  for left in [11, 10, 9, 4] { wrist.battery(left, charging: false) }
  #expect(scene.news == [.battery], "said once")
  wrist.battery(3, charging: true)
  #expect(scene.news.count == 1)
  wrist.battery(3, charging: false)
  _ = wrist.start(nil, untitled: "Réunion")
  scene.ear.seconds(1)
  wrist.space()
  scene.room = 1_000
  wrist.space()
  #expect(scene.news == [.battery, .batteryStop, .spaceStop])
  #expect(wrist.store.recordings.compactMap(\.head.why).sorted() == ["battery", "space"])
}

@Test func aNoteEndsAfterTwoMinutes() async throws {
  let scene = Scene()
  let wrist = scene.wrist()
  #expect(wrist.startNote() == .yes)
  #expect(wrist.saying == "note" && wrist.run == nil)
  scene.ear.seconds(119)
  #expect(wrist.saying == "note" && wrist.said == 119)
  scene.ear.seconds(1)
  try await until { wrist.saying == nil }
  #expect(wrist.store.waiting.notes == 1)
  // Or when the user says so.
  _ = wrist.startNote()
  scene.ear.seconds(3)
  wrist.stopNote()
  #expect(wrist.store.waiting.notes == 2)
}

@Test func aQuestionLeavesOnlyWhenItsUserSendsIt() async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  let heads = { desk.asked.compactMap { $0["head"] as? [String: Any] } }
  #expect(wrist.startQuestion() == .busy && scene.ear.opened == 0, "nothing is recorded")
  desk.state = answered(5)
  await wrist.pass()
  #expect(wrist.startQuestion() == .yes && wrist.saying == "question")
  #expect(wrist.run?.own == false && wrist.seconds == 300, "the meeting is still the phone's")
  scene.ear.seconds(4)
  #expect(wrist.said == 4 && wrist.seconds == 300)
  await wrist.pass()
  #expect(heads().isEmpty, "the phone hears nothing of it yet")
  wrist.dropQuestion()
  #expect(wrist.saying == nil && scene.ear.hear == nil && wrist.store.recordings.isEmpty)
  // Sent, about the meeting that was on: what comes after it changes nothing.
  _ = wrist.startQuestion()
  scene.ear.seconds(3)
  desk.state = State(rev: 6)
  await wrist.pass()
  let id = try #require(wrist.sendQuestion())
  #expect(wrist.store.waiting == Waiting(questions: 1))
  await wrist.pass()
  let head = try #require(heads().last)
  #expect(head["id"] as? String == id && head["kind"] as? String == "question" && head["key"] as? String == hublot && head["over"] as? Bool == true)
  // Sent before a word was said.
  desk.state = answered(7)
  await wrist.pass()
  _ = wrist.startQuestion()
  #expect(wrist.sendQuestion() == nil && wrist.store.waiting.questions == 1 && wrist.saying == nil)
  // The meeting became confidential while it was being said.
  _ = wrist.startQuestion()
  scene.ear.seconds(2)
  wrist.told(confidential(8))
  #expect(wrist.saying == nil && scene.ear.hear == nil && wrist.store.waiting.questions == 1)
}

@Test func aQuestionIsHeardForAMinuteAndWaitsForItsUser() async throws {
  let scene = Scene()
  let wrist = scene.wrist()
  wrist.told(answered(5))
  _ = wrist.startQuestion()
  scene.ear.seconds(59)
  #expect(wrist.cut == nil)
  scene.ear.seconds(1)
  try await until { wrist.cut == "long" && !scene.news.isEmpty }
  #expect(scene.ear.hear == nil && scene.news == [.interrupted] && wrist.saying == "question" && wrist.said == 60)
  #expect(wrist.sendQuestion() != nil && wrist.store.waiting.questions == 1)
  // Cut by a call: what was heard may still be sent, or not.
  _ = wrist.startQuestion()
  scene.ear.seconds(2)
  scene.ear.lost("call")
  try await until { wrist.cut == "call" }
  #expect(wrist.startNote() == .busy)
  wrist.dropQuestion()
  #expect(wrist.store.waiting.questions == 1 && wrist.saying == nil)
  // Nor does an empty battery send it, or a full watch.
  let ends = ["battery": { wrist.battery(3, charging: false) }, "space": { scene.room = 1_000; wrist.space() }]
  for why in ends.keys.sorted() {
    #expect(wrist.startQuestion() == .yes)
    scene.ear.seconds(2)
    wrist.battery(9, charging: false)
    ends[why]?()
    try await until { wrist.cut == why }
    #expect(wrist.store.waiting.questions == 1 && wrist.said == 2)
    wrist.dropQuestion()
  }
  #expect(!scene.news.contains { $0 != .interrupted }, "nor is a battery that runs low said for so short a time")
}

@Test func aQuestionThatWasBeingSaidWhenTheAppStoppedGoesToNobody() {
  let scene = Scene()
  do {
    let wrist = scene.wrist()
    wrist.told(answered(5))
    _ = wrist.startQuestion()
    scene.ear.seconds(5)
    scene.ear.close()
  }
  let wrist = scene.wrist()
  #expect(wrist.store.recordings.isEmpty && wrist.saying == nil)
  let left = try? FileManager.default.contentsOfDirectory(atPath: wrist.store.folder.path)
  #expect(left?.isEmpty == true, "nor its sound")
}

@Test func aProposedQuestionIsPutNowOrNotAtAll() async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  #expect(await wrist.ask("five") == nil && desk.did.isEmpty, "nothing is recorded")
  wrist.told(answered(5))
  desk.near = false
  #expect(await wrist.ask("five") == nil)
  desk.near = true
  await wrist.pass()
  #expect(desk.did.isEmpty, "it is not put later, about other words")
  // One name, however many times the phone has to be asked.
  desk.deaf = 1
  let id = try #require(await wrist.ask("open"))
  #expect(desk.done.map { $0["id"] as? String } == [id] && desk.done[0]["what"] as? String == "open" && desk.done[0]["key"] as? String == hublot)
  // Refused: the phone says why, or nothing.
  desk.does = false
  #expect(await wrist.ask("open") == nil)
  (desk.state, desk.refuses) = (answered(6), "Trop de questions attendent déjà une réponse.")
  let known = try #require(await wrist.ask("five"))
  #expect(wrist.asked(known)?.answer == desk.refuses)
}

@Test func thePageOfAQuestionSaysWhereItIs() async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  wrist.told(answered(5))
  _ = wrist.startQuestion()
  scene.ear.seconds(3)
  desk.near = false
  let id = try #require(wrist.sendQuestion())
  #expect(wrist.stands(id) == .kept)
  desk.near = true
  #expect(wrist.stands(id) == .leaves)
  await wrist.pass()
  #expect(wrist.stands(id) == .full, "the phone of this test has no room")
  var rev = 5
  let page = { (state: String, near: Bool) in
    rev += 1
    wrist.told(answered(rev, near: near, asked: [one(id, state, answer: "Thomas.")]))
    return wrist.stands(id)
  }
  #expect(page("writes", true) == .writes)
  #expect(page("waits", true) == .searches, "about to leave")
  #expect(page("waits", false) == .waits("MacBook de Camille"))
  #expect(page("runs", false) == .searches && page("dances", true) == .searches, "a word of a later phone")
  desk.near = false
  #expect(wrist.stands(id) == .away)
  #expect(page("done", true) == .over && page("none", true) == .over && page("nothing", true) == .over, "what came stays, the phone near or far")
  // The recording is over: the phone no longer says which computer.
  desk.near = true
  wrist.told(State(rev: 90, asked: [one(id, "waits")]))
  #expect(wrist.stands(id) == .waits(nil))
  // It is here, or the phone says where it is; or neither: its page has nothing to wait for.
  let missing = { wrist.isMissing(id) }
  #expect(!missing())
  wrist.told(State(rev: 91))
  #expect(!missing() && wrist.stands(id) == .full)
  try wrist.store.told(Told(id: id, have: [0], all: true, secret: false, full: false))
  #expect(missing() && wrist.stands(id) == .leaves)
}

/// The screens of a watch, and how many times it was felt on the wrist.
@MainActor private func screens(_ wrist: Wrist, felt: @escaping @MainActor (Tap) -> Void = { _ in }) throws -> Model {
  let json = try Data(contentsOf: URL(filePath: #filePath).appending(path: "../../../words/words.json").standardized)
  return Model(wrist: wrist, json: json, choice: UserDefaults(suiteName: "wrist-tests-\(UUID().uuidString)")!, tap: felt, allowed: { true })
}

/// watchOS keeps a band under a page, nearly as high as the button on the latest watches: what is read would lose as much. The button goes
/// down into it, as far as the round corners let it be whole: `corners`, in points. All of it was measured on each watch.
@MainActor @Test(arguments: zip([
  Size("SE 40 mm", 162, 197, top: 47.5, band: 19), Size("SE 44 mm", 184, 224, top: 55, band: 22), Size("Series 9 41 mm", 176, 215, top: 54, band: 26),
  Size("Series 9 45 mm", 198, 242, top: 60, band: 27), Size("Series 11 42 mm", 187, 223, top: 56, band: 31), Size("Series 11 46 mm", 208, 248, top: 62, band: 36),
  Size("Ultra 3", 211, 257, top: 66, band: 40),
], [0.75, 2.25, 4, 5.5, 8, 12, 16.5]))
func theButtonOfEachPageIsAtTheBottomOfTheScreen(watch: Size, corners: Double) async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  let model = try screens(wrist)
  var under: [String: Double] = [:]
  func look(_ page: String) throws {
    model.look()
    under[page] = try left(under: WatchView(model: model), on: watch, words: .large)
    under[page + ", large words"] = try left(under: WatchView(model: model), on: watch, words: .accessibility2)
  }
  desk.state = answered(5, asked: [one("a", "done", answer: "Thomas.")])
  await wrist.pass()
  model.show("a")
  try look("an answer")
  // The end of it is read by scrolling: what waits there is not seen under the button.
  desk.state = answered(6, asked: [one("a", "done", answer: String(repeating: "Thomas sends the measures. ", count: 20))])
  await wrist.pass()
  try look("a long answer")
  #expect(wrist.startQuestion() == .yes)
  model.home(.question)
  try look("a question")
  wrist.dropQuestion()
  model.home(.note)
  try look("a note")
  model.home()
  #expect(wrist.start(atelier, untitled: "Réunion") == .yes)
  try look("a recording")
  wrist.battery(Wrist.batteryLow, charging: false)
  try await until { model.low }
  try look("a low battery")
  model.readLow()
  #expect(await wrist.pause(try #require(wrist.run)))
  try look("a pause")
  #expect(under.count == 14 && under.values.allSatisfy { $0 >= corners && $0 < max(corners, 6) + 1.5 }, "\(under)")
}

@MainActor @Test func anAnswerIsFeltOnceAndGoesWithItsMeeting() async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  var felt = 0
  let model = try screens(wrist) { _ in felt += 1 }
  let says = { (state: State) in
    wrist.told(state)
    model.look()
  }
  says(answered(5, asked: [one("a", "runs")]))
  model.show("a")
  #expect(model.path == [.answer("a")] && model.shown?.stands == .searches && felt == 0)
  // It comes while its user looks: felt once, and the phone need not announce it.
  says(answered(6, asked: [one("a", "done", answer: "Thomas.")]))
  model.look()
  #expect(model.shown?.stands == .over && felt == 1)
  await wrist.pass()
  #expect(desk.did == ["read"] && desk.done[0]["question"] as? String == "a")
  // Opened again later, it is not felt.
  model.home(.ask)
  model.show("a")
  #expect(felt == 1)
  // The meeting became confidential: nothing of it is left on the wrist, whatever was open.
  says(confidential(7))
  #expect(model.path.isEmpty && !model.above)
  for (rev, page) in [(8, Place.ask), (10, .question)] {
    says(answered(rev))
    if page == .question { #expect(wrist.startQuestion() == .yes) }
    model.home(page)
    model.look()
    #expect(model.path == [page])
    says(confidential(rev + 1))
    #expect(model.path.isEmpty && wrist.store.recordings.isEmpty, "\(page)")
  }
}

@MainActor @Test func anAnswerIsNotDrawnWithTheWristDown() throws {
  let scene = Scene()
  let wrist = scene.wrist()
  let model = try screens(wrist)
  // The meeting is over: no minutes take its place.
  var state = answered(5, asked: [one("a", "done", answer: "Thomas.")])
  state.live = nil
  wrist.told(state)
  model.show("a")
  #expect(model.run == nil && model.shown?.asked?.answer == "Thomas.")
  #expect(try isDrawn(Reply(model: model, id: "a"), dim: false))
  #expect(try !isDrawn(Reply(model: model, id: "a"), dim: true))
}

@MainActor @Test func aNoticeOpensTheAnswerPutFromThisWristOnly() async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  let model = try screens(wrist)
  wrist.told(answered(5, asked: [one("a", "runs")]))
  model.left = true
  // The phone has said nothing yet: it is asked first.
  desk.state = answered(6, asked: [one("a", "done", answer: "Thomas.")])
  model.opened(answer: "a")
  try await until { model.path == [.answer("a")] }
  #expect(model.shown?.asked?.answer == "Thomas." && !model.left)
  let hellos = { desk.asked.count { $0["ask"] as? String == "hello" } }
  // The second one goes with the word that it was read.
  try await until { hellos() == 2 }
  // Put on the phone: this watch has nothing of it.
  model.home()
  model.opened(answer: "b")
  try await until { hellos() == 3 }
  try await Task.sleep(for: .milliseconds(50))
  #expect(model.path.isEmpty)
}

@MainActor @Test func aProposedQuestionWithoutAnAnswerSaysSo() async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  let model = try screens(wrist)
  desk.state = answered(5)
  await wrist.pass()
  model.look()
  model.open(.ask)
  desk.near = false
  model.ask("five")
  try await until { !model.busy }
  #expect(model.path == [.ask, .said(model.words["no_answer"])])
  model.back()
  // Not agreed to on the phone meanwhile: the page says it by itself.
  var first = answered(6)
  first.ask?.agreed = false
  desk.near = true
  (desk.state, desk.does) = (first, false)
  model.ask("five")
  try await until { !model.busy }
  #expect(model.path == [.ask] && model.state.ask?.agreed == false)
}

@Test func whatMayBeAskedIsWhatThePhoneSays() {
  let wrist = Scene().wrist()
  #expect(!wrist.mayAsk && !wrist.proposes)
  wrist.told(answered(5))
  #expect(wrist.mayAsk && wrist.proposes, "five minutes are there")
  var state = answered(6)
  state.live?.since = Int(at) - 299
  wrist.told(state)
  #expect(wrist.mayAsk && !wrist.proposes)
  // Without the watch's microphone there is nothing to ask yet.
  (state.rev, state.mic) = (7, false)
  wrist.told(state)
  #expect(!wrist.mayAsk)
  // Confidential, an older phone, a computer that does not answer.
  for (rev, change) in [(8, { $0.live?.secret = true; $0.live?.key = nil }), (9, { $0.live?.key = nil }), (10, { $0.ask = nil })] as [(Int, (inout State) -> Void)] {
    var state = answered(rev)
    change(&state)
    wrist.told(state)
    #expect(!wrist.mayAsk && wrist.startQuestion() == .busy)
  }
  // The watch records by itself: the phone's AI knows nothing of it.
  wrist.told(answered(11))
  _ = wrist.start(nil, untitled: "Réunion")
  #expect(!wrist.mayAsk && !wrist.proposes)
}

@Test func thePhonesRecordingIsAskedAndMarksWaitForIt() async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  desk.state = State(rev: 5, live: live())
  await wrist.pass()
  let run = try #require(wrist.run)
  #expect(!run.own && run.title == "Point Hublot" && wrist.seconds == 300)
  desk.deaf = 1
  #expect(await wrist.pause(run), "asked twice, with one id")
  desk.state = State(rev: 6, live: live(paused: true))
  #expect(await wrist.aside(run, true))
  #expect(wrist.run?.paused == "user" && wrist.seconds == 60)
  desk.near = false
  #expect(await wrist.stop(run) == false)
  _ = wrist.mark(run)
  #expect(wrist.asks.marks == 1)
  await wrist.pass()
  #expect(desk.did == ["pause", "aside"])
  // Kept if the app stops, said when the phone is back.
  desk.near = true
  await scene.wrist().pass()
  #expect(desk.did == ["pause", "aside", "mark"])
  let said = try #require(desk.done.last?["at"] as? String)
  #expect(ISO8601DateFormatter().date(from: said)?.timeIntervalSince1970 == at)
  #expect(scene.wrist().asks.marks == 0)
}

@Test func whatIsTickedStaysOnItsPageUntilItIsLeft() async {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  let all = (1...3).map { ToDo(id: $0, text: "\($0)") }
  let report = Report(title: "Point Cygne", minutes: 9, brief: "", actions: [all[2]])
  wrist.told(State(rev: 2, actions: all, open: 3, report: report))
  // The phone answers with what is left.
  var empty = report
  empty.actions = []
  desk.state = State(rev: 3, actions: [all[1]], open: 1, report: empty)
  wrist.tick(all[2], true)
  wrist.tick(all[0], true)
  await wrist.pass()
  #expect(wrist.asks.ticks.isEmpty && wrist.state.actions == [all[1]])
  #expect(wrist.page.actions == all && wrist.page.report?.actions == [all[2]] && wrist.ticks == [1: true, 3: true])
  wrist.tick(all[0], false)
  #expect(wrist.ticks == [1: false, 3: true])
  wrist.turned()
  #expect(wrist.page.actions == [all[1]] && wrist.ticks == [1: false], "said when the phone is back")
}

@Test func onlyTheLastWordOnAnActionIsSaid() async {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  desk.near = false
  let action = ToDo(id: 4, text: "Prévenir le support")
  wrist.tick(action, true)
  wrist.tick(ToDo(id: 5, text: "Relire la page"), true)
  wrist.tick(action, false)
  #expect(wrist.asks.ticks == [5: true, 4: false])
  desk.near = true
  await wrist.pass()
  #expect(desk.done.map { $0["action"] as? Int } == [5, 4] && desk.done.map { $0["done"] as? Bool } == [true, false])
}

@Test func whatAnOlderPhoneDoesNotKnowKeepsNothingElseBack() async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  desk.near = false
  _ = wrist.startNote()
  scene.ear.seconds(1)
  wrist.stopNote()
  _ = wrist.start(nil, untitled: "Réunion")
  scene.ear.seconds(1)
  _ = await wrist.stop(try #require(wrist.run))
  wrist.asks.add(Ask(what: "sing"))
  wrist.tick(ToDo(id: 4, text: "Prévenir le support"), true)
  desk.near = true
  let kind = { (ask: [String: Any]) in (ask["head"] as? [String: Any])?["kind"] as? String }
  desk.unknown = { $0["do"] as? String == "sing" || kind($0) == "note" }
  await wrist.pass()
  #expect(desk.did == ["sing", "tick"])
  #expect(wrist.asks.first == nil, "not said for ever")
  #expect(wrist.store.recordings.map(\.head.kind).sorted() == ["meeting", "note"], "the sound stays until its app is updated")
  #expect(desk.asked.count { kind($0) == "meeting" } == 1)
}

/// What the two apps say to each other, in this version, then in each released one: theirs is never written again
/// (`docs/contracts.md` §12, Between versions).
private func examples() throws -> [[String: Any]] {
  let fixtures = URL(filePath: #filePath).appending(path: "../../../../../../fixtures").standardized
  let released = try FileManager.default.contentsOfDirectory(at: fixtures.appending(path: "data-folders"), includingPropertiesForKeys: nil)
    .map { $0.appending(path: "wrist.json") }.filter { FileManager.default.fileExists(atPath: $0.path) }
  return try ([fixtures.appending(path: "wrist/said.json")] + released).map { try JSONSerialization.jsonObject(with: Data(contentsOf: $0)) as! [String: Any] }
}

private func decoded<T: Decodable>(_ of: Any?) throws -> T {
  try JSONDecoder().decode(T.self, from: JSONSerialization.data(withJSONObject: try #require(of)))
}

/// What it is made of, with a word for each kind of value; what is not there and nothing are the same.
private func made(_ of: Any) -> String {
  switch of {
  case let of as [String: Any]:
    return "{" + of.filter { !($0.value is NSNull) }.sorted { $0.key < $1.key }.map { "\($0.key): \(made($0.value))" }.joined(separator: ", ") + "}"
  case let of as [Any]: return "[" + (of.first.map(made) ?? "") + "]"
  case is String: return "text"
  case let of as NSNumber: return CFGetTypeID(of) == CFBooleanGetTypeID() ? "yes or no" : "number"
  default: return "nothing"
  }
}

@Test func whatIsSaidIsWhatEachVersionOfThePhoneReads() async throws {
  let scene = Scene()
  let (wrist, desk) = (scene.wrist(), scene.desk)
  desk.state = State(rev: 5, live: live())
  await wrist.pass()
  let run = try #require(wrist.run)
  _ = wrist.mark(run)
  _ = await wrist.pause(run)
  _ = await wrist.resume(run)
  _ = await wrist.aside(run, true)
  _ = await wrist.stop(run)
  wrist.tick(ToDo(id: 4, text: "Prévenir le support"), true)
  _ = await wrist.startOnPhone("meeting:cygne")
  _ = await wrist.startOnPhone(nil)
  await wrist.forgetStart()
  desk.state = answered(6)
  await wrist.pass()
  for proposed in ["five", "open"] { wrist.read(try #require(await wrist.ask(proposed))) }
  await wrist.pass()
  let watch = try #require(examples()[0]["watch"] as? [String: [String: Any]])
  let expected = watch.values.filter { $0["ask"] as? String != "head" }
  let words = { (of: [String: Any]) in "\(of["ask"] ?? "") \(of["do"] ?? "")" }
  for one in expected { #expect(desk.asked.contains { words($0) == words(one) && made($0) == made(one) }, "\(one)") }
  #expect(Set(expected.map(words)) == Set(desk.asked.map(words)), "nothing else is")
  for name in ["head", "note", "question"] {
    let head = try #require(watch[name]?["head"] as? [String: Any])
    let read: Head = try decoded(head)
    let said = try JSONSerialization.jsonObject(with: JSONEncoder().encode(read)) as! [String: Any]
    #expect(NSDictionary(dictionary: said) == NSDictionary(dictionary: head.filter { !($0.value is NSNull) }.merging(["stretches": said["stretches"]!]) { $1 }))
    #expect(read.stretches == (try decoded(head["stretches"]) as [Stretch]) && read.stretches.count == (head["stretches"] as! [Any]).count)
  }
}

@Test func whatEachVersionOfThePhoneAnswersIsRead() throws {
  for said in try examples() {
    let phone = try #require(said["phone"] as? [String: Any])
    func answer(_ name: String) throws -> Answer { try decoded(phone[name]) }
    let id = "0c7d1f2e-5a3b-4c6d-8e9f-a0b1c2d3e4f5"
    let whole = State(
      rev: 1_798_203_900_000, lang: "fr", mic: true, warn: true,
      live: Live(key: "meeting:2026-12-25-1400-hublot", title: "Point Hublot", secret: false, paused: true, interrupted: "call", recorded: 60, since: 1_798_203_840, aside: true),
      meetings: [Coming(key: "event:cygne", start: 1_798_207_200, end: 1_798_210_800, title: "Point Cygne", place: "Salle Pléiade", call: "Teams")],
      until: 1_798_808_700, actions: [ToDo(id: 4, text: "Prévenir le support", due: "2026-12-26")], open: 3,
      report: Report(title: "Atelier Brindille", minutes: 42, project: "Brindille", brief: "Deux écrans de moins.", actions: [ToDo(id: 5, text: "Relire la page", due: "vendredi")]),
      secret: [id], ask: Answerer(by: "MacBook de Camille", near: true, agreed: true),
      asked: [
        Asked(
          id: "10000000-0000-4000-8000-00000000000b", key: "meeting:2026-12-25-1400-hublot", text: "Qu’est-ce qui reste à trancher ?", state: "done",
          answer: "Le nombre de sites.\nThomas demande à Karim d’ici lundi.", more: true, at: 1_400, who: "Thomas")
      ])
    #expect(try answer("state").state == whole)
    let nothing = State(rev: 1_798_203_900_001, lang: "en", mic: false, warn: false, live: nil, meetings: nil, until: 1_798_808_700, actions: nil, open: 0, report: nil, secret: [])
    #expect(try answer("nothing").state == nothing)
    #expect(try answer("told").told == Told(id: id, have: [0, 2], all: false, secret: false, full: false))
    #expect(try answer("done").done == true && answer("unknown").unknown == true)
    let face = Face(rev: 1_798_203_900_000, live: .init(paused: false, recorded: 60, since: 1_798_203_840), next: .init(start: 1_798_207_200, end: 1_798_210_800, title: "Point Cygne"))
    #expect(try decoded(said["face"]) == face)
  }
}

@Test func whatEachVersionOfTheWatchKeptIsStillThere() throws {
  for said in try examples() {
    let head = try #require(((said["watch"] as? [String: Any])?["note"] as? [String: Any])?["head"])
    let expected: Head = try decoded(head)
    let folder = FileManager.default.temporaryDirectory.appending(path: "kept-\(UUID().uuidString)")
    let at = folder.appending(path: expected.id)
    try FileManager.default.createDirectory(at: at, withIntermediateDirectories: true)
    try JSONSerialization.data(withJSONObject: head).write(to: at.appending(path: "head.json"))
    try JSONSerialization.data(withJSONObject: try #require(said["kept"])).write(to: at.appending(path: "own.json"))
    let own = Own(title: "Point Cygne", place: "Salle Pléiade", secret: false, paused: "call")
    #expect(Store(folder: folder).recordings == [Kept(head: expected, own: own)])
  }
}

@Test func aNoteStoppedAtOnceIsSaidWithoutAnySoundAndForgottenOnceThePhoneTookIt() async throws {
  let said = try examples()[0]
  let scene = Scene()
  let wrist = scene.wrist()
  scene.desk.near = false
  #expect(wrist.startNote() == .yes)
  wrist.stopNote()
  let head = try #require(wrist.store.recordings.first?.head)
  let expected = try #require((said["watch"] as? [String: [String: Any]])?["nothing heard"]?["head"])
  #expect(made(try JSONSerialization.jsonObject(with: JSONEncoder().encode(head))) == made(expected))
  var told: Told = try decoded((said["phone"] as? [String: [String: Any]])?["taken"]?["told"])
  told.id = head.id
  try wrist.store.told(told)
  #expect(wrist.store.recordings.isEmpty)
}

/// The watch app was never opened since: the face has the phone's hand-over alone.
@Test func aMeetingOfMondayHandedOverAloneIsOnTheFaceOnMondayMorning() throws {
  let friday = Int(at)
  let monday = friday + 63 * 3600
  let wrist = Scene().wrist()
  wrist.handed(Data(#"{"rev":7,"live":null,"next":{"start":\#(monday),"end":\#(monday + 1_800),"title":"Point Cygne"}}"#.utf8))
  let moments = wrist.onFace.moments(friday)
  #expect(moments[0] == Moment(from: friday, to: monday - 86_399, meeting: nil), "announced a day before")
  let shown = try #require(moments.last { $0.from <= monday - 1_800 })
  #expect(shown.meeting?.title == "Point Cygne")
}

@Test func aStateThatComesLateSaysNothingAndASecretTitleGoesAtOnce() throws {
  let scene = Scene()
  let wrist = scene.wrist()
  _ = wrist.start(atelier, untitled: "Réunion")
  let id = try #require(wrist.store.recordings.first?.head.id)
  wrist.told(State(rev: 9, lang: "fr", secret: [id]))
  #expect(wrist.run?.secret == true && wrist.run?.title == "")
  wrist.told(State(rev: 8, lang: "en"))
  #expect(wrist.state.lang == "fr")
  #expect(scene.wrist().state.rev == 9, "read again")
  // From a later app: what is not understood is left alone.
  wrist.told(Data(#"{"rev":12}"#.utf8))
  #expect(wrist.state.rev == 9)
}

@Test func whatTheSystemHandsOverIsShownUntilThePhoneSpeaks() throws {
  let scene = Scene()
  let wrist = scene.wrist()
  let now = Int(at)
  let next = Coming(key: "event:a", start: now + 600, end: now + 2_400, title: "Atelier Brindille")
  wrist.told(State(rev: 5, live: live(), meetings: [next]))
  let face = { (rev: Int) in Data(#"{"rev":\#(rev),"live":{"paused":true,"recorded":90,"since":0},"next":{"start":\#(now + 60),"end":\#(now + 90),"title":"Point Cygne"}}"#.utf8) }
  wrist.handed(face(5))
  #expect(wrist.run?.title == "Point Hublot" && wrist.onFace.moments(now)[0].meeting == next, "the phone said more")
  wrist.handed(face(6))
  #expect(wrist.run == Run(own: false, title: "", secret: false, paused: "user", aside: false) && wrist.seconds == 90)
  #expect(wrist.onFace.moments(now)[0].meeting?.title == "Point Cygne" && wrist.onFace.moments(now + 100)[0].meeting == nil)
  // Emptied: it is over, and nothing comes.
  wrist.handed(nil)
  #expect(wrist.run == nil && wrist.onFace.moments(now)[0].meeting == nil && wrist.onFace.recording == nil)
  // From a later app.
  wrist.handed(Data("[]".utf8))
  #expect(wrist.run == nil)
  // The phone speaks again. Of a confidential recording, nothing was handed over: it goes on.
  var secret = live()
  secret.secret = true
  wrist.told(State(rev: 8, live: secret))
  wrist.handed(nil)
  #expect(wrist.run?.secret == true && wrist.onFace.recording == nil)
}

@Test func aMeetingDaysAwayIsOnTheFaceADayBeforeIt() {
  let noon = 1_800_000_000
  let soon = Coming(key: "event:a", start: noon + 7_200, end: noon + 9_000, title: "Atelier")
  let later = Coming(key: "event:b", start: noon + 3 * 86_400, end: noon + 3 * 86_400 + 1_800, title: "Point")
  // Friday evening, a meeting on Monday: nothing until the day before it, then the meeting as any other.
  let alone = OnFace(meetings: [later]).moments(noon)
  let dayBefore = later.start - 86_399
  #expect(Array(alone.prefix(2)) == [Moment(from: noon, to: dayBefore, meeting: nil), Moment(from: dayBefore, to: later.start - 3_600, meeting: later)])
  #expect(Array(alone.suffix(2)) == [Moment(from: later.start, to: later.end, meeting: later), Moment(from: later.end, to: nil, meeting: nil)])
  #expect(zip(alone, alone.dropFirst()).allSatisfy { $0.to == $1.from })
  // After a meeting of today too.
  let both = OnFace(meetings: [soon, later]).moments(noon)
  let gap = both.firstIndex { $0.meeting == nil }!
  #expect(both[gap] == Moment(from: soon.end, to: dayBefore, meeting: nil))
  #expect(both[gap + 1].meeting == later)
}

@Test func aWatchFaceTellsTheNextMeetingByTheMinuteAndNothingOfAConfidentialOne() throws {
  let noon = 1_800_000_000
  let hidden = Coming(key: "secret:1", start: noon + 600, end: noon + 1_200, title: "")
  let atelier = Coming(key: "event:a", start: noon + 7_200, end: noon + 9_000, title: "Atelier", place: "Salle")
  let moments = OnFace(meetings: [hidden, atelier]).moments(noon + 30)
  #expect(moments.allSatisfy { $0.meeting != hidden })
  // One hour before, then every minute, then until its end, then nothing.
  #expect(moments[0] == Moment(from: noon + 30, to: noon + 3_600, meeting: atelier))
  #expect(moments[1...60].map(\.to) == (1...60).map { noon + 3_600 + $0 * 60 })
  #expect(Array(moments[61...]) == [Moment(from: noon + 7_200, to: noon + 9_000, meeting: atelier), Moment(from: noon + 9_000, to: nil, meeting: nil)])
  for none in [[hidden], nil] as [[Coming]?] { #expect(OnFace(meetings: none).moments(noon) == [Moment(from: noon, to: nil, meeting: nil)]) }

  // The reminder of the phone says its own name for a meeting, and only its time when it is confidential.
  let state = State(meetings: [hidden, atelier])
  #expect([("a", 0), ("1799", hidden.start), ("b", 5)].map { state.about(Reminder(id: $0, at: $1)) } == [atelier, hidden, nil])

  let scene = Scene()
  let wrist = scene.wrist()
  wrist.told(State(rev: 2, live: live(), meetings: [hidden, atelier]))
  #expect(wrist.onFace.recording?.title == "Point Hublot" && wrist.onFace.meetings == [atelier])
  // A clock that runs is not a reason to draw again; a pause is.
  var (one, two) = (wrist.onFace, wrist.onFace)
  one.recording?.since = 100
  two.recording?.since = 101
  #expect(two.since(one) == one)
  two.recording?.paused = true
  #expect(two.since(one) != one)
}

@Test func theWordsAreThereInBothLanguagesAndSayTheTime() throws {
  let json = try Data(contentsOf: URL(filePath: #filePath).appending(path: "../../../words/words.json").standardized)
  let (words, english) = (Words(json, "fr"), Words(json, "en"))
  #expect(words.keys == english.keys && words.keys.count > 80)
  #expect(english.keys.allSatisfy { !english[$0].replacing(/\{(n|h|m|day|name|time|title|when)\}/, with: "").contains("{") })
  #expect(words["touch"] == "Touchez votre iPhone")
  #expect(["call", "", "rain"].map(words.cut) == ["Un appel a pris le micro", "Le micro s’est arrêté", "Le micro s’est arrêté"])
  #expect(["long", "battery", "space"].map(words.cut) == ["Une minute au plus", "Batterie presque vide", "Plus de place sur la montre"])
  #expect([7.9, 1458, 3723].map(words.clock) == ["0:07", "24:18", "1:02:03"])
  #expect([3, 2520, 3900].map(words.long) == ["1 min", "42 min", "1 h 05"])
  #expect([7.9, 480, 1458, 3723].map(words.spoken) == ["7 s", "8 min", "24 min 18 s", "1 h 02"])
  let due = [nil, "quand il pourra", "2026-11-23", "2026-11-25", "2026-11-26", "2026-11-27", "2026-11-28", "2026-12-08", "2026-11-02"].map {
    words.due($0, today: "2026-11-26")
  }
  #expect(due.map { $0?.text } == [nil, "quand il pourra", "En retard, lundi", "En retard, hier", "Aujourd’hui", "Demain", "Samedi", "8 déc.", "En retard, 2 nov."])
  #expect(due.map { $0?.late } == [nil, false, true, true, false, false, false, false, true])
  // French writes « 1er », for the first only.
  let firsts = ["2027-01-01", "2027-01-02", "2027-01-11", "2027-01-21", "2026-11-01"]
  #expect(firsts.map { words.due($0, today: "2026-11-26")?.text } == ["1er janv.", "2 janv.", "11 janv.", "21 janv.", "En retard, 1er nov."])
  #expect(firsts.map { english.due($0, today: "2026-11-26")?.text } == ["Jan 1", "Jan 2", "Jan 11", "Jan 21", "Overdue, Nov 1"])
  let zone = try #require(TimeZone(identifier: "Europe/Paris"))
  let start = 1_795_699_800
  let meeting = Coming(key: "event:a", start: start, end: start + 3_600, title: "Atelier Brindille", place: "Salle Pléiade")
  #expect([3_600, 341, 1, 0, 3_660].map { words.at(meeting, start - $0, zone) } == ["dans 60 min", "dans 6 min", "dans 1 min", "14:30", "14:30"])
  #expect(words.place(meeting, zone) == "14:30, Salle Pléiade")
  #expect(Words.choose("", "de-DE") == "en" && Words.choose("", "fr-CA") == "fr")
}
