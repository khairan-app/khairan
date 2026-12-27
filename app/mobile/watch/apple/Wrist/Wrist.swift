// The watch, without its screen: what is under way, whichever microphone hears it, and what each button does. The Kotlin twin is
// `Wrist.kt`: same rules, same tests.

import Foundation

/// The watch's own microphone.
protocol Ear: AnyObject, Sendable {
  /// `open`, `denied`, or what else has it: `call`, `app`, `microphone`. `hear`: what it hears, on a thread of its own. `lost`: it
  /// was taken away; it stays closed.
  func open(hear: @escaping @Sendable ([Int16]) -> Void, lost: @escaping @Sendable (String) -> Void) -> String
  /// Nothing more is heard once it returns.
  func close()
}

/// A recording that is not over.
struct Run: Equatable, Sendable {
  /// With the watch's microphone; otherwise the phone's.
  var own: Bool
  var title: String
  var secret: Bool
  /// `nil`: it records. `user`, `call`, `app`, `microphone`, `killed`.
  var paused: String?
  var aside: Bool
}

/// What is said once, with a vibration.
enum News { case interrupted, battery, batteryStop, spaceStop }

/// How a touch on « Démarrer » ended.
enum Started { case yes, denied, busy, noRoom, away, touch }

/// Where a question put from the wrist is.
enum Stands: Equatable, Sendable {
  /// On its way to the phone; here until the phone is beside the watch, or has room.
  case leaves, kept, full
  /// The phone writes its text.
  case writes
  /// The computer is out of reach: its name, if the phone says it.
  case waits(String?)
  case searches
  /// The phone has it, and is out of reach.
  case away
  /// Nothing more comes: `Asked` says what came.
  case over
}

final class Wrist: @unchecked Sendable {
  /// Two minutes, and one.
  static let noteLasts = 120.0
  static let questionLasts = 60.0
  /// Enough was said for a question that the watch proposes.
  static let proposesFrom = 300.0
  static let batteryLow = 10
  static let batteryStop = 3
  private static let levelsKept = 48
  /// An hour and a half of sound, and an hour.
  private static let roomToStart = 22 * 1024 * 1024
  private static let roomToGoOn = 14 * 1024 * 1024

  let store: Store
  let asks: Asks
  private let stateFile: URL
  private let ear: Ear
  private let link: Link
  /// Bytes the watch may still write.
  private let free: @Sendable () -> Int
  private let now: @Sendable () -> Date
  private let encoder: @Sendable () throws -> FrameMaker
  private let lock = NSRecursiveLock()
  private let sender: Sender
  /// Of its own: the thread that hears never waits for one that closes the microphone.
  private let levelLock = NSLock()
  private var heard: [Float] = []
  private var recorder: Recorder?
  private var warned = false
  private var told: State
  private var face: Face?

  /// What is shown changed.
  var changed: @Sendable () -> Void = {}
  /// To be said once, with a vibration.
  var news: @Sendable (News) -> Void = { _ in }
  /// Something may leave: `pass` is called.
  var leaves: @Sendable () -> Void = {}

  /// Who the answers of the phone are for.
  private final class Back: @unchecked Sendable { weak var wrist: Wrist? }

  init(
    folder: URL, ear: Ear, link: Link, app: String, free: @escaping @Sendable () -> Int, lately: (URL) -> Bool = Store.lately,
    now: @escaping @Sendable () -> Date = { Date() }, encoder: @escaping @Sendable () throws -> FrameMaker = { try SystemFrames() }
  ) {
    store = Store(folder: folder.appending(path: "recordings"), lately: lately)
    asks = Asks(folder.appending(path: "asks.json"))
    stateFile = folder.appending(path: "state.json")
    told = (try? Data(contentsOf: stateFile)).flatMap { try? JSONDecoder().decode(State.self, from: $0) } ?? State()
    (self.ear, self.link, self.free, self.now, self.encoder) = (ear, link, free, now, encoder)
    let back = Back()
    sender = Sender(store: store, asks: asks, link: link, app: app) { back.wrist?.told($0) }
    back.wrist = self
    store.changed = { [weak self] in
      self?.changed()
      self?.leaves()
    }
  }

  // MARK: what is there

  /// With what the system handed over since the phone last spoke. It has no title, and says nothing of a confidential recording.
  var state: State {
    lock.withLock {
      guard let face, face.rev > told.rev, face.live != nil || told.live?.secret != true else { return told }
      var state = told
      state.live = face.live.map {
        Live(title: "", secret: false, paused: $0.paused, interrupted: nil, recorded: $0.recorded, since: $0.since, aside: false)
      }
      return state
    }
  }

  /// What the system handed over since the phone last spoke; `.some(nil)`: nothing comes any more.
  var handedNext: Face.Next?? { lock.withLock { face.flatMap { $0.rev > told.rev ? .some($0.next) : nil } } }

  private var own: Kept? { store.recordings.last { !$0.head.over } }

  var run: Run? {
    if let kept = own, kept.head.kind == "meeting" {
      let aside = kept.head.asides.last.map { $0[1] == nil } ?? false
      return Run(own: true, title: kept.own.title, secret: kept.own.secret, paused: kept.own.paused, aside: aside)
    }
    return state.live.map { Run(own: false, title: $0.title, secret: $0.secret, paused: $0.paused ? $0.interrupted ?? "user" : nil, aside: $0.aside) }
  }

  /// What is being said, `note` or `question`. The phone may record a meeting meanwhile.
  var saying: String? { own.flatMap { $0.head.kind == "meeting" ? nil : $0.head.kind } }

  /// Seconds of it.
  var said: Double { own.map { $0.head.kind == "meeting" ? 0 : seconds(of: $0) } ?? 0 }

  /// Why the microphone no longer hears the question being said: `long`, or what took it. Its user may still send it.
  var cut: String? { own.flatMap { $0.head.kind == "question" ? $0.own.paused : nil } }

  /// Seconds recorded of the meeting: pauses do not count.
  var seconds: Double {
    if let kept = own, kept.head.kind == "meeting" { return seconds(of: kept) }
    guard let live = state.live else { return 0 }
    return live.paused ? Double(live.recorded) : max(0, now().timeIntervalSince1970 - Double(live.since))
  }

  private func seconds(of kept: Kept) -> Double {
    let with = lock.withLock { recorder }
    return with?.id == kept.head.id ? with?.seconds ?? 0 : kept.head.seconds
  }

  /// The last levels heard by the watch, 0 to 1, about eight a second.
  var levels: [Float] { levelLock.withLock { heard } }

  var near: Bool { link.near }

  private var clock: String {
    let at = ISO8601DateFormatter()
    at.timeZone = .current
    return at.string(from: now())
  }

  // MARK: recording

  /// With the watch's own microphone. Nothing of it was open before.
  func start(_ meeting: Coming?, untitled: String) -> Started { begin("meeting", meeting?.key, meeting?.title ?? untitled, meeting?.place) }

  func startNote() -> Started { begin("note", nil, "", nil) }

  /// A question about what the phone records.
  func startQuestion() -> Started {
    guard let about = state.askable else { return .busy }
    return begin("question", about, "", nil)
  }

  private func begin(_ kind: String, _ key: String?, _ title: String, _ place: String?) -> Started {
    lock.withLock {
      if own != nil { return .busy }
      guard free() >= Wrist.roomToStart, let id = try? store.begin(kind: kind, key: key, title: title, place: place) else { return .noRoom }
      // A question is too short to say that power runs low.
      warned = kind == "question"
      let answer = open(of(id))
      if answer != "open" {
        recorder = nil
        try? store.forget(id)
      }
      return answer == "open" ? .yes : answer == "denied" ? .denied : .busy
    }
  }

  private func open(_ with: Recorder) -> String {
    guard (try? with.open()) != nil else { return "microphone" }
    let answer = ear.open(hear: { [weak self] in self?.hear(with, $0) }, lost: { [weak self] in self?.lost(with, $0) })
    if answer != "open" {
      try? with.pause(answer == "denied" ? "microphone" : answer)
      return answer
    }
    recorder = with
    changed()
    return answer
  }

  private func hear(_ with: Recorder, _ sound: [Int16]) {
    guard (try? with.add(sound)) != nil else { return over(with, "space") }
    let parts = stride(from: 0, to: sound.count, by: rate / 8).map { at in
      let part = sound[at..<min(at + rate / 8, sound.count)]
      let power = (part.reduce(0.0) { $0 + Double($1) * Double($1) } / Double(part.count)).squareRoot() / Double(Int16.max)
      return Float(min(1, max(0.05, (20 * log10(max(power, 1e-4)) + 60) / 48)))
    }
    levelLock.withLock { heard = (heard + parts).suffix(Wrist.levelsKept) }
    switch store.recording(with.id)?.head.kind {
    case "note" where with.seconds >= Wrist.noteLasts: over(with, "user")
    case "question" where with.seconds >= Wrist.questionLasts: lost(with, "long")
    default: break
    }
  }

  /// From the thread that hears: it may not wait for its own end.
  private func over(_ with: Recorder, _ why: String) {
    DispatchQueue.global().async { [self] in
      if why == "space" { runsOut(with.id, why, .spaceStop) } else { stopOwn(with.id, why) }
    }
  }

  /// No power or no room is left: what was recorded is kept. Of a question, it waits for its user, who alone sends it.
  private func runsOut(_ id: String, _ why: String, _ said: News) {
    if store.recording(id)?.head.kind == "question" { lost(lock.withLock { of(id) }, why) } else if stopOwn(id, why) { news(said) }
  }

  private func lost(_ with: Recorder, _ why: String) {
    DispatchQueue.global().async { [self] in
      let mine = lock.withLock {
        guard recorder === with, store.recording(with.id)?.own.paused == nil else { return false }
        close(with, why)
        return true
      }
      guard mine else { return }
      if store.recording(with.id)?.head.kind == "note" { stopOwn(with.id, "user") } else { news(.interrupted) }
    }
  }

  /// What was heard is kept, even when the disk refuses its last words.
  private func close(_ with: Recorder, _ why: String) {
    ear.close()
    try? with.pause(why)
    levelLock.withLock { heard = [] }
  }

  // Each of these is of the recording the user sees: the phone may record too.

  /// `false`: the phone did not answer.
  func pause(_ run: Run) async -> Bool {
    guard run.own else { return await asked(Ask(what: "pause")) }
    lock.withLock {
      if let with = recorder, store.recording(with.id)?.own.paused == nil { close(with, "user") }
    }
    return true
  }

  /// Only the user goes on: never the end of a call.
  func resume(_ run: Run) async -> Bool {
    guard run.own else { return await asked(Ask(what: "resume")) }
    return lock.withLock {
      guard let kept = own, kept.own.paused != nil else { return true }
      return open(of(kept.head.id)) == "open"
    }
  }

  /// After the app was stopped, none is there yet.
  private func of(_ id: String) -> Recorder {
    if let recorder, recorder.id == id { return recorder }
    return Recorder(store: store, id: id, clock: { self.clock }, encoder: encoder)
  }

  /// The second it was at.
  func mark(_ run: Run) -> Double {
    let at = seconds
    if run.own {
      lock.withLock { if let kept = own { try? of(kept.head.id).mark() } }
    } else {
      asks.add(Ask(what: "mark", at: clock))
      leaves()
    }
    return at
  }

  func aside(_ run: Run, _ on: Bool) async -> Bool {
    guard run.own else { return await asked(Ask(what: "aside", on: on)) }
    lock.withLock { if let kept = own { try? of(kept.head.id).aside(on) } }
    return true
  }

  /// `false`: it goes on, the phone did not answer.
  func stop(_ run: Run) async -> Bool {
    guard run.own else { return await asked(Ask(what: "stop")) }
    if let kept = own { stopOwn(kept.head.id, "user") }
    return true
  }

  func stopNote() {
    if let kept = own, kept.head.kind == "note" { stopOwn(kept.head.id, "user") }
  }

  /// Its user sends what they said. `nil`: they said nothing.
  func sendQuestion() -> String? {
    guard let id = own?.head.id, saying == "question" else { return nil }
    stopOwn(id, "user")
    if store.recording(id)?.head.pieces != 0 { return id }
    try? store.forget(id)
    return nil
  }

  /// They do not: it goes to nobody.
  func dropQuestion() {
    lock.withLock {
      guard let id = own?.head.id, saying == "question" else { return }
      ear.close()
      recorder = nil
      levelLock.withLock { heard = [] }
      try? store.forget(id)
    }
  }

  /// `false`: it was over.
  @discardableResult private func stopOwn(_ id: String, _ why: String) -> Bool {
    lock.withLock {
      guard store.recording(id)?.head.over == false else { return false }
      ear.close()
      let with = of(id)
      // The disk may be full: what is written stays, and the next start says that it is over.
      if (try? with.stop(why)) == nil { try? with.stop(why) }
      recorder = nil
      levelLock.withLock { heard = [] }
      return true
    }
  }

  /// Said once under ten percent. Near the end it stops by itself, while there is still power to write it.
  func battery(_ percent: Int, charging: Bool) {
    guard let kept = own, kept.own.paused == nil, !charging else { return }
    if percent <= Wrist.batteryStop {
      runsOut(kept.head.id, "battery", .batteryStop)
    } else if percent <= Wrist.batteryLow, !lock.withLock({ warned }) {
      lock.withLock { warned = true }
      news(.battery)
    }
  }

  /// To be called now and then while it records.
  func space() {
    guard free() < Wrist.roomToGoOn, let kept = own, kept.own.paused == nil else { return }
    runsOut(kept.head.id, "space", .spaceStop)
  }

  // MARK: the phone

  /// Asks the phone to record with its own microphone: it starts if Khairan is on its screen, otherwise the user touches it there.
  func startOnPhone(_ key: String?) async -> Started {
    guard let answer = await answer(Ask(what: "start", key: key)) else { return .away }
    return answer.done == true ? .yes : .touch
  }

  /// They no longer want to.
  func forgetStart() async { _ = await answer(Ask(what: "forget")) }

  // MARK: the AI of the user's computer

  /// Something may be asked now about what the phone records.
  var mayAsk: Bool { run?.own == false && state.askable != nil && (state.mic || proposes) }

  var proposes: Bool { run?.own == false && seconds >= Wrist.proposesFrom }

  func asked(_ id: String) -> Asked? { state.asked?.first { $0.id == id } }

  /// The phone has it, and says nothing of it.
  func isMissing(_ id: String) -> Bool { asked(id) == nil && store.recording(id) == nil }

  func stands(_ id: String) -> Stands {
    guard let one = asked(id) else { return store.recording(id) == nil ? .leaves : store.waiting.full ? .full : near ? .leaves : .kept }
    if one.over { return .over }
    if !near { return .away }
    switch one.state {
    case "writes": return .writes
    // Within reach, it is about to have it.
    case "waits" where state.ask?.near != true: return .waits(state.ask?.by)
    default: return .searches
    }
  }

  /// Puts one of the questions that the watch proposes: now, or not at all, as it is about what was just said. `nil`: no answer, or
  /// the phone does not say why.
  func ask(_ proposed: String) async -> String? {
    guard let about = state.askable else { return nil }
    let ask = Ask(what: "ask", key: about, proposed: proposed)
    let done = await asked(ask)
    return done || asked(ask.id) != nil ? ask.id : nil
  }

  /// The answer to `question` was shown here: the phone does not announce it.
  func read(_ question: String) {
    asks.add(Ask(what: "read", question: question))
    leaves()
  }

  /// What was ticked since the page was opened stays on it, to be read and taken back, though the phone no longer gives it.
  private struct Here {
    var action: ToDo
    var done: Bool
    /// Where it was: in what is left to do, and in the last report.
    var toDo: Int?
    var report: Int?
  }
  private var here: [Here] = []

  /// The page « À faire » or the last report was left.
  func turned() {
    lock.withLock { here = [] }
    changed()
  }

  /// `state` for the pages, with what was ticked there.
  var page: State {
    var state = state
    for one in lock.withLock({ here }) {
      if let at = one.toDo, let all = state.actions, !all.contains(where: { $0.id == one.action.id }) { state.actions?.insert(one.action, at: min(at, all.count)) }
      if let at = one.report, let all = state.report?.actions, !all.contains(where: { $0.id == one.action.id }) {
        state.report?.actions.insert(one.action, at: min(at, all.count))
      }
    }
    return state
  }

  var ticks: [Int: Bool] { lock.withLock { here.reduce(into: [:]) { $0[$1.action.id] = $1.done } }.merging(asks.ticks) { $1 } }

  func tick(_ action: ToDo, _ done: Bool) {
    let page = page
    lock.withLock {
      if let known = here.firstIndex(where: { $0.action.id == action.id }) {
        here[known].done = done
      } else {
        here.append(Here(action: action, done: done, toDo: page.actions?.firstIndex(of: action), report: page.report?.actions.firstIndex(of: action)))
        // The first of the page is put back first: each finds its place.
        here.sort { ($0.toDo ?? $0.report ?? 0) < ($1.toDo ?? $1.report ?? 0) }
      }
    }
    asks.add(Ask(what: "tick", at: clock, action: action.id, done: done))
    changed()
    leaves()
  }

  private func asked(_ ask: Ask) async -> Bool { await answer(ask)?.done == true }

  /// Twice, with the same id: the phone does it once.
  private func answer(_ ask: Ask) async -> Answer? {
    for _ in 0..<2 {
      if let answer = await sender.does(ask) {
        return answer
      }
    }
    return nil
  }

  /// What the phone says now, asked or not.
  func told(_ new: State) {
    let later = lock.withLock {
      guard new.rev > told.rev else { return false }
      told = new
      return true
    }
    guard later else { return }
    // Before it is shown: a title that is no longer to be seen goes at once.
    for id in new.secret ?? [] {
      try? store.change(id) { _, own in
        own.secret = true
        own.title = ""
        own.place = nil
      }
    }
    // Nor is anything asked about it.
    if new.live?.secret == true { dropQuestion() }
    try? JSONEncoder().encode(new).write(to: stateFile, options: Store.whole)
    changed()
  }

  func told(_ said: Data) {
    if let state = try? JSONDecoder().decode(State.self, from: said) { told(state) }
  }

  /// What the system hands over, from the phone. Nothing in it: nothing to show, or nothing wanted here.
  func handed(_ said: Data?) {
    let new = said.map { try? JSONDecoder().decode(Face.self, from: $0) } ?? Face(rev: state.rev + 1)
    guard let new else { return }
    lock.withLock { face = new }
    changed()
  }

  /// Says and sends all that can be, now.
  func pass() async {
    guard await sender.hello() != nil else { return }
    await sender.pass()
    changed()
  }
}
