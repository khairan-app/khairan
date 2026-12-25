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
  case toDo
  case report
  /// Something was recorded: is it on the phone? `why`: it ended without the user.
  case sent(id: String, note: Bool, why: String?)
  case said(String)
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
  private(set) var note = false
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
    (state, run, note, waiting, ticks, near) = (wrist.page, wrist.run, wrist.note, wrist.store.waiting, wrist.ticks, wrist.near)
    kept = wrist.store.recordings.map(\.head).filter(\.over).reduce(into: [:]) { $0[$1.id] = $1.seconds }
    let lang = Words.choose(state.lang, Locale.current.language.languageCode?.identifier ?? "en")
    if lang != words.lang { words = Words(json, lang) }
    if over { (left, low, marked) = (false, false, nil) }
    // Two minutes went by: it ended by itself.
    if !note, path.last == .note, let id = noteID { home(.sent(id: id, note: true, why: nil)) }
    if !note { noteID = nil }
    draw()
  }

  @ObservationIgnored private var noteID: String?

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
      home(.sent(id: kept.id, note: kept.kind == "note", why: news == .batteryStop ? "battery" : "space"))
    }
  }

  /// What did not work, above the recording.
  var told: Bool { if case .said = path.last { true } else { false } }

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
        noteID = wrist.store.recordings.last { !$0.head.over }?.head.id
      }
    }
  }

  func finishNote() {
    let id = noteID
    off { [self] in
      noteID = nil
      await Task.detached { [wrist] in wrist.stopNote() }.value
      look()
      home(id.map { .sent(id: $0, note: true, why: nil) })
    }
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
