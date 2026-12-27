// What the screens show and what they do. No microphone nor link here: `WatchApp.swift` gives the real ones.

import Foundation
import Observation

/// Where the user is, above the home screen.
enum Place: Hashable {
  case before(Coming?)
  case microphones(Coming?)
  /// The phone waits to be touched.
  case touch(Coming?)
  case note
  /// What to ask about the meeting that the phone records.
  case ask
  /// The question being said.
  case question
  /// What became of one.
  case answer(String)
  case toDo
  case report
  /// Something was recorded: is it on the phone? `why`: it ended without the user.
  case sent(id: String, note: Bool, why: String?)
  case said(String)
}

/// A question put from the wrist, as its page shows it.
struct Shown: Equatable {
  var id: String
  var asked: Asked?
  var stands: Stands
}

/// Light: something was done. Strong: something stopped.
enum Tap { case light, strong }

@MainActor @Observable final class Model {
  @ObservationIgnored let wrist: Wrist
  @ObservationIgnored private let json: Data
  @ObservationIgnored private let choice: UserDefaults
  @ObservationIgnored private let tap: @MainActor (Tap) -> Void
  /// Asks the user once whether the microphone may be used.
  @ObservationIgnored private let allowed: @MainActor () async -> Bool

  var path: [Place] = []
  /// The recording goes on, the user looks at something else.
  var left = false
  private(set) var busy = false
  private(set) var state: State
  private(set) var run: Run?
  /// What is being said, `note` or `question`.
  private(set) var saying: String?
  /// Why the question being said is no longer heard.
  private(set) var cut: String?
  private(set) var waiting = Waiting()
  /// Seconds of each recording that is over and not all sent.
  private(set) var kept: [String: Double] = [:]
  private(set) var ticks: [Int: Bool] = [:]
  /// The phone is beside the watch, as it was found a moment ago.
  private(set) var near = false
  private(set) var words: Words
  /// The one to be read, under ten percent.
  private(set) var low = false
  private(set) var marked: Double?

  /// Draws the watch face again.
  @ObservationIgnored var draws: (OnFace) -> Void = { _ in } {
    didSet { draw() }
  }
  @ObservationIgnored private var drawn: OnFace?

  private func draw() {
    let shown = wrist.onFace.since(drawn)
    if shown == drawn { return }
    drawn = shown
    draws(shown)
  }

  init(
    wrist: Wrist, json: Data, choice: UserDefaults = .standard, tap: @escaping @MainActor (Tap) -> Void,
    allowed: @escaping @MainActor () async -> Bool
  ) {
    (self.wrist, self.json, self.choice, self.tap, self.allowed) = (wrist, json, choice, tap, allowed)
    state = wrist.page
    words = Words(json, Words.choose(wrist.state.lang, Locale.current.language.languageCode?.identifier ?? "en"))
    look()
    wrist.changed = { [weak self] in Task { @MainActor in self?.look() } }
    wrist.leaves = { [weak self] in Task { @MainActor in self?.pass() } }
    wrist.news = { [weak self] news in Task { @MainActor in self?.hears(news) } }
  }

  func look() {
    let over = run != nil && wrist.run == nil
    (state, run, saying, cut) = (wrist.page, wrist.run, wrist.saying, wrist.cut)
    (waiting, ticks, near) = (wrist.store.waiting, wrist.ticks, wrist.near)
    kept = wrist.store.recordings.map(\.head).filter(\.over).reduce(into: [:]) { $0[$1.id] = $1.seconds }
    let lang = Words.choose(state.lang, Locale.current.language.languageCode?.identifier ?? "en")
    if lang != words.lang { words = Words(json, lang) }
    if over { (left, low, marked) = (false, false, nil) }
    follow()
    if saying == nil { sayingID = nil }
    draw()
  }

  var note: Bool { saying == "note" }

  /// The note or the question being said.
  @ObservationIgnored private var sayingID: String?
  /// The question on the page.
  private(set) var shown: Shown?

  /// A page goes with what it is about.
  private func follow() {
    switch path.last {
    // Two minutes went by: it ended by itself.
    case .note where !note: if let sayingID { home(.sent(id: sayingID, note: true, why: nil)) }
    case .ask where state.askable == nil: home()
    case .question where run?.secret == true: drop()
    case .answer(let id):
      let (before, now) = (shown?.id == id ? shown : nil, wrist.asked(id))
      // Its meeting became confidential, or it was given up on the phone: nothing of it stays here.
      if now == nil, before?.asked != nil || run?.secret == true { return home() }
      shown = Shown(id: id, asked: now, stands: wrist.stands(id))
      guard let now, now.over, before?.asked?.over != true else { return }
      wrist.read(id)
      if before != nil { tap(.light) }
    default: break
    }
  }

  func pass() {
    look()
    Task {
      await wrist.pass()
      look()
    }
  }

  private func hears(_ news: News) {
    tap(news == .battery ? .light : .strong)
    look()
    switch news {
    case .interrupted: break
    case .battery: low = true
    case .batteryStop, .spaceStop:
      guard let kept = wrist.store.recordings.last(where: \.head.over)?.head else { break }
      home(kept.kind == "question" ? .answer(kept.id) : .sent(id: kept.id, note: kept.kind == "note", why: news == .batteryStop ? "battery" : "space"))
    }
  }

  /// A page above the recording: what is asked about it, or what did not work.
  var above: Bool {
    switch path.last {
    case .ask, .question, .answer, .said: true
    default: false
    }
  }

  func readLow() { low = false }

  // MARK: where

  func open(_ place: Place) { if path.last != place { path.append(place) } }

  func back() { if !path.isEmpty { path.removeLast() } }

  func home(_ then: Place? = nil) { path = then.map { [$0] } ?? [] }

  /// From a watch face, the stack or a reminder: a page, never a recording. `reminder`: the meeting it was about.
  func opened(_ what: String, _ reminder: Reminder? = nil) {
    left = true
    switch what {
    case "record":
      if run == nil { home(.before(reminder.flatMap(state.about) ?? state.next(Int(Date().timeIntervalSince1970)))) } else { left = false }
    case "note": if !note { home(.note) }
    case "actions": home(.toDo)
    case "report": home(.report)
    default: left = false
    }
  }

  /// From the notification of the phone, touched on the wrist. One about a question put on the phone opens nothing here.
  func opened(answer id: String) {
    left = false
    Task {
      if wrist.asked(id)?.over != true { await wrist.pass() }
      look()
      if wrist.asked(id) != nil { show(id) }
    }
  }

  // MARK: the microphones

  /// The watch's, until the user chose the phone's.
  var ownChosen: Bool {
    get { choice.object(forKey: "own") as? Bool ?? true }
    set { choice.set(newValue, forKey: "own") }
  }

  /// With the watch's microphone, or the phone's: the user's last choice, when there is one to make.
  func own(_ meeting: Coming?) -> Bool {
    if meeting?.secret == true || !state.mic { return false }
    return near ? ownChosen : true
  }

  func chooses(_ meeting: Coming?) -> Bool { near && state.mic && meeting?.secret != true }

  // MARK: the buttons

  /// One at a time.
  private func off(_ what: @escaping @MainActor () async -> Void) {
    if busy { return }
    busy = true
    Task {
      await what()
      busy = false
      look()
    }
  }

  private func record(_ how: @escaping @Sendable () -> Started, _ then: @escaping @MainActor () -> Void) async {
    guard await allowed() else { return home(.said(words["denied"])) }
    // Away from the screen: opening a microphone may take a moment.
    switch await Task.detached(operation: how).value {
    case .yes: then()
    case .denied: home(.said(words["denied"]))
    case .noRoom: home(.said(words["no_room"]))
    default: home(.said(words["busy"]))
    }
  }

  /// The user touched « Démarrer ».
  func start(_ meeting: Coming?) {
    off { [self] in
      if case .touch = path.last { await wrist.forgetStart() }
      guard own(meeting) || path.contains(.touch(meeting)) else {
        switch await wrist.startOnPhone(meeting?.key) {
        case .yes: home()
        case .touch: open(.touch(meeting))
        default: open(.said(words["no_answer"]))
        }
        return
      }
      await record({ [wrist] in wrist.start(meeting, untitled: "") }) { [self] in
        left = false
        home()
      }
    }
  }

  func forgetStart() {
    off { [self] in
      await wrist.forgetStart()
      home()
    }
  }

  func startNote() {
    off { [self] in
      await record({ [wrist] in wrist.startNote() }) { [self] in
        home(.note)
        look()
        sayingID = wrist.store.recordings.last { !$0.head.over }?.head.id
      }
    }
  }

  func finishNote() {
    let id = sayingID
    off { [self] in
      sayingID = nil
      await Task.detached { [wrist] in wrist.stopNote() }.value
      look()
      home(id.map { .sent(id: $0, note: true, why: nil) })
    }
  }

  // MARK: a question

  /// What the phone records may be asked about.
  var mayAsk: Bool { state.askable != nil && wrist.mayAsk }

  /// Enough of it was said for the questions that the watch proposes.
  var proposes: Bool { state.askable != nil && wrist.proposes }

  /// Those already put about it, from this wrist.
  var already: [Asked] { state.asked?.filter { $0.key == state.askable } ?? [] }

  func show(_ question: String) {
    shown = nil
    home(.answer(question))
    look()
  }

  func ask(_ proposed: String) {
    off { [self] in
      if let id = await wrist.ask(proposed) { return show(id) }
      look()
      // The page says it when it is for the user to agree first.
      if path.last == .ask, state.ask?.agreed == true { open(.said(words["no_answer"])) }
    }
  }

  func startQuestion() {
    if wrist.state.askable == nil { return look() }
    off { [self] in
      await record({ [wrist] in wrist.startQuestion() }) { [self] in
        home(.question)
        look()
      }
    }
  }

  func sendQuestion() {
    off { [self] in
      let id = await Task.detached { [wrist] in wrist.sendQuestion() }.value
      if let id { show(id) } else { home(.ask) }
    }
  }

  /// Going back: it is not sent.
  func drop() {
    if path.last == .question { home() }
    Task.detached { [wrist] in wrist.dropQuestion() }
  }

  /// It left, and the phone says nothing of it: once asked again, there is nothing to show.
  func missing(_ question: String) async {
    try? await Task.sleep(for: .seconds(10))
    if Task.isCancelled { return }
    await wrist.pass()
    look()
    if path.last == .answer(question), wrist.asked(question) == nil, wrist.stands(question) == .leaves, near { home() }
  }

  func mark(_ run: Run) {
    let at = wrist.mark(run)
    marked = at
    tap(.light)
    Task {
      try? await Task.sleep(for: .seconds(1.5))
      if marked == at { marked = nil }
    }
  }

  /// What the phone may not answer.
  private func asked(_ what: @escaping @MainActor () async -> Bool) {
    off { [self] in if await !what() { open(.said(words["no_answer"])) } }
  }

  func pause(_ run: Run) { asked { [wrist] in await wrist.pause(run) } }

  func aside(_ run: Run) { asked { [wrist] in await wrist.aside(run, !run.aside) } }

  func resume(_ run: Run) {
    guard run.own else { return asked { [wrist] in await wrist.resume(run) } }
    off { [self] in
      if await !allowed() { return open(.said(words["denied"])) }
      if await !wrist.resume(run) { open(.said(words["busy"])) }
    }
  }

  func stop(_ run: Run) {
    let id = run.own ? wrist.store.recordings.last { !$0.head.over }?.head.id : nil
    off { [self] in
      if await !wrist.stop(run) { return open(.said(words["no_answer"])) }
      look()
      if let id { home(.sent(id: id, note: false, why: nil)) }
    }
  }

  func tick(_ action: ToDo) {
    wrist.tick(action, ticks[action.id] != true)
    tap(.light)
    look()
  }

  /// It is on the phone.
  func gone(_ id: String) -> Bool { kept[id] == nil }

  func said(_ id: String) { if gone(id) { tap(.light) } }
}
