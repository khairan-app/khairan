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
  /// Told which button was touched.
  var asked: ((String) -> Void)?
  private var activity: Activity<RecordingAttributes>?
  private var last: OutsideArgs?
  private var after = AfterStop()
  private var watching: [any NSObjectProtocol] = []

  init() {
    let center = NotificationCenter.default
    watching = [
      center.addObserver(forName: recordingAsked, object: nil, queue: .main) { [weak self] note in
        guard let what = note.object as? String else { return }
        MainActor.assumeIsolated { self?.asked?(what) }
      },
      // The system ends an activity after some hours, and lets the app start another one only on the screen.
      center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
        MainActor.assumeIsolated {
          guard let self, let last = self.last else { return }
          self.show(last)
        }
      },
    ]
    // Left by an app that was stopped: it says nothing true any more.
    let old = Activity<RecordingAttributes>.activities
    Task { for one in old { await one.end(nil, dismissalPolicy: .immediate) } }
  }

  func show(_ what: OutsideArgs) {
    last = what
    after.follow(what)
    // Bars that are not refreshed would say that it still listens.
    let content = ActivityContent(state: what.state, staleDate: what.stage == "paused" ? nil : Date(timeIntervalSinceNow: 90))
    if let activity, activity.activityState == .active || activity.activityState == .stale {
      Task { await activity.update(content) }
      return
    }
    // Put away by the user: not shown again before the next recording.
    if activity?.activityState == .dismissed { return }
    guard ActivityAuthorizationInfo().areActivitiesEnabled, UIApplication.shared.applicationState != .background else { return }
    activity = try? Activity.request(attributes: RecordingAttributes(), content: content)
  }

  func hide() {
    last = nil
    after.over()
    guard let activity else { return }
    self.activity = nil
    Task { await activity.end(nil, dismissalPolicy: .immediate) }
  }
}

extension OutsideArgs {
  fileprivate var state: RecordingAttributes.ContentState {
    .init(
      stage: stage, title: title, line: line, recorded: recorded, since: Date(timeIntervalSinceNow: -recorded), share: share, bars: bars,
      mark: mark, pause: pause, resume: resume, stop: stop, gone: gone)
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
