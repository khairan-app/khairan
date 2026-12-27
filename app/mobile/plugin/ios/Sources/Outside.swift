// What a recording shows outside the app: the Dynamic Island, the lock screen, the Smart Stack of a watch. What it says is
// decided in Rust (`outside.rs`), which leaves out what is confidential. Also what keeps the app running after
// « Arrêter », when no sound does any more.

import ActivityKit
import BackgroundTasks
import UIKit

struct OutsideArgs: Decodable {
  let stage: String
  let title: String
  let line: String
  let recorded: Double
  let share: Double?
  let left: Double
  let bars: [Int]
  let mark: String
  let pause: String
  let resume: String
  let stop: String
  let gone: String
}

@MainActor
final class Outside {
  /// Told which button was touched, also the one that started the app.
  var asked: ((String) -> Void)? {
    didSet { hears() }
  }
  private var activity: Activity<RecordingAttributes>?
  private var last: OutsideArgs?
  /// When what `last` counts would have begun: it is drawn again seconds after it was said.
  private var since = Date()
  private var answer: RecordingAttributes.ContentState.Answer?
  private var after = AfterStop()
  private var watching: [any NSObjectProtocol] = []
  private let notices: Notices
  /// Seconds an app that starts has to resume.
  private static let waits = 15.0
  /// Seconds a touch on the island leads to an answer. iOS shuts it before, and it then has its buttons again.
  private static let keeps = 15.0

  init(_ notices: Notices) {
    self.notices = notices
    let center = NotificationCenter.default
    watching = [
      center.addObserver(forName: LeftToAsk.left, object: nil, queue: .main) { [weak self] _ in
        MainActor.assumeIsolated { self?.hears() }
      },
      // The system ends an activity after some hours, and lets the app start another one only on the screen.
      center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
        MainActor.assumeIsolated {
          guard let self else { return }
          self.answer = nil
          if let last = self.last { self.draw(last) } else { self.nothing() }
        }
      },
    ]
    // Left by an app that was stopped: it says nothing true any more. But « Reprendre », touched on it, may be what starts this one,
    // and iOS stops a recording that has no activity beside it.
    var old = Activity<RecordingAttributes>.activities
    if UIApplication.shared.applicationState == .background, !old.isEmpty {
      activity = old.removeFirst()
      DispatchQueue.main.asyncAfter(deadline: .now() + Self.waits) { [weak self] in
        MainActor.assumeIsolated { if let self, self.last == nil { self.hide() } }
      }
    }
    Task { [old] in for one in old { await one.end(nil, dismissalPolicy: .immediate) } }
  }

  private func hears() {
    guard let asked, let what = LeftToAsk.take() else { return }
    // On what an app that was stopped has left, only « Reprendre » finds something to do.
    if last == nil, what != "resume" { nothing() }
    asked(what)
  }

  /// Nothing is recorded, and the user knows it.
  private func nothing() {
    hide()
    notices.nothingIsPaused()
  }

  private func content(_ what: OutsideArgs) -> ActivityContent<RecordingAttributes.ContentState> {
    var state = what.state(since: since)
    if what.stage == "recording" { state.answer = answer }
    // Bars that are not refreshed would say that it still listens.
    return ActivityContent(state: state, staleDate: what.stage == "paused" ? nil : Date(timeIntervalSinceNow: 90))
  }

  /// An answer has come while another app is on the screen: the island opens on it, for the few seconds iOS gives it. Whether
  /// it did. A locked phone, and the wrist with it, only says that it has come: the notification does. So does one whose screen
  /// is shown to others, or filmed.
  func opens(on what: NoticeArgs) async -> Bool {
    guard let seen = what.glimpse, let last, last.stage == "recording", let activity, activity.activityState == .active,
      UIApplication.shared.applicationState == .background, UIApplication.shared.isProtectedDataAvailable, !Self.isSeenByOthers
    else { return false }
    answer = .init(question: what.body, text: seen.text, said: seen.said, ready: what.title, meeting: what.meeting)
    DispatchQueue.main.asyncAfter(deadline: .now() + Self.keeps) { [weak self, answer] in
      MainActor.assumeIsolated { if let self, self.answer == answer { self.closes(on: [what.meeting]) } }
    }
    // iOS wants a sound, and a meeting is being recorded.
    let alert = AlertConfiguration(title: "\(what.title)", body: "\(what.body)", sound: .named("Silence.wav"))
    await activity.update(content(last), alertConfiguration: alert)
    return true
  }

  private static var isSeenByOthers: Bool {
    UIApplication.shared.connectedScenes.contains { ($0 as? UIWindowScene)?.screen.isCaptured == true }
  }

  /// These answers were read, or may no longer be shown.
  func closes(on all: [String]) {
    guard let shown = answer, all.contains(shown.meeting) else { return }
    answer = nil
    if let last { draw(last) }
  }

  /// What is recorded, as it is now.
  func show(_ what: OutsideArgs) {
    since = Date(timeIntervalSinceNow: -what.recorded)
    draw(what)
  }

  private func draw(_ what: OutsideArgs) {
    let before = last
    last = what
    after.follow(what)
    if answer != nil {
      // iOS opens the island once it has drawn what came with the alert, a second or two later: bars that move meanwhile would take
      // its place, and the island would stay shut. The clock runs by itself.
      if let before, before.goesOn(in: what) { return }
      // Paused, stopped, or confidential from now on: the answer goes at once.
      answer = nil
    }
    let content = content(what)
    if let activity, activity.activityState == .active || activity.activityState == .stale {
      // Nor does what waited for its turn take the place of an answer that has come since.
      Task { if self.answer == nil { await activity.update(content) } }
      return
    }
    // Put away by the user: not shown again before the next recording.
    if activity?.activityState == .dismissed { return }
    guard ActivityAuthorizationInfo().areActivitiesEnabled, UIApplication.shared.applicationState != .background else { return }
    activity = try? Activity.request(attributes: RecordingAttributes(), content: content)
  }

  func hide() {
    last = nil
    answer = nil
    after.over()
    // If « Reprendre » waits, it resumed nothing.
    LeftToAsk.answer(false)
    guard let activity else { return }
    self.activity = nil
    Task { await activity.end(nil, dismissalPolicy: .immediate) }
  }
}

extension OutsideArgs {
  /// Whether `other` is the same recording as far as an answer about it goes: what is heard, and the room left for it, may differ.
  fileprivate func goesOn(in other: OutsideArgs) -> Bool {
    (stage, title) == (other.stage, other.title)
  }

  fileprivate func state(since: Date) -> RecordingAttributes.ContentState {
    .init(
      stage: stage, title: title, line: line, recorded: recorded, since: since, share: share, bars: bars, mark: mark, pause: pause,
      resume: resume, stop: stop, gone: gone)
  }
}

/// The end of the text, once the microphone is closed and the phone in a pocket: iOS leaves half a minute, or longer to a
/// task it shows itself, that only a touch in the app may start.
@MainActor
private final class AfterStop {
  private static let name = "app.khairan.mobile.text"
  /// Seconds of sound that half a minute is enough for.
  private static let short = 120.0
  private var words = UIBackgroundTaskIdentifier.invalid
  private var known = false
  private var asked = false
  private var long: BGContinuedProcessingTask?

  func follow(_ what: OutsideArgs) {
    guard what.stage == "closing" || what.stage == "writing" else { return over() }
    if words == .invalid {
      words = UIApplication.shared.beginBackgroundTask(withName: "khairan.text") { [weak self] in
        MainActor.assumeIsolated { self?.endWords() }
      }
    }
    if what.left > Self.short, !asked, UIApplication.shared.applicationState == .active { ask(what) }
    long?.progress.completedUnitCount = Int64((what.share ?? 0) * 100)
    long?.updateTitle(what.title, subtitle: what.line)
  }

  private func ask(_ what: OutsideArgs) {
    asked = true
    if !known {
      known = BGTaskScheduler.shared.register(forTaskWithIdentifier: Self.name, using: .main) { [weak self] task in
        MainActor.assumeIsolated { self?.takes(task) }
      }
    }
    let request = BGContinuedProcessingTaskRequest(identifier: Self.name, title: what.title, subtitle: what.line)
    // Not there in a simulator, and refused when iOS is busy: the text then goes on when the app is back.
    try? BGTaskScheduler.shared.submit(request)
  }

  private func takes(_ task: BGTask) {
    guard asked, let task = task as? BGContinuedProcessingTask else { return task.setTaskCompleted(success: true) }
    task.progress.totalUnitCount = 100
    // The time is up, or the user said no. What is written is kept.
    task.expirationHandler = { [weak self] in
      Task { @MainActor in
        self?.long = nil
        task.setTaskCompleted(success: false)
      }
    }
    long = task
  }

  func over() {
    asked = false
    long?.progress.completedUnitCount = 100
    long?.setTaskCompleted(success: true)
    long = nil
    endWords()
  }

  private func endWords() {
    guard words != .invalid else { return }
    UIApplication.shared.endBackgroundTask(words)
    words = .invalid
  }
}
