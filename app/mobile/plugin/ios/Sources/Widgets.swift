// What the app does for its widgets: the folder they read, drawing them again, hearing what was ticked, and looking at the
// calendar now and then while the app is closed, and at the computer while a summary is awaited. What they show is decided in Rust (`widgets.rs`).

import BackgroundTasks
import UIKit
import WidgetKit

struct PartsArgs: Decodable {
  /// `meetings`, `actions`, `notes` or `look`.
  let parts: [String]
}

struct FolderAnswer: Encodable {
  let path: String
}

final class Widgets {
  /// Which widgets draw which part of the file (`gen/apple/Island/Tiles.swift`).
  private static let kinds = ["meetings": ["next"], "actions": ["todo"]]
  private static let calendar = "app.khairan.mobile.calendar"
  /// iOS chooses the moment, by the habits of the user: this is only the soonest.
  private static let rest = 3600.0
  /// While a summary is awaited: the computer is looked at during the same time of iOS.
  private static let soon = 900.0

  /// Said by the app each time it starts.
  private var awaited = false
  private var news: ((String) -> Void)?
  /// The time iOS gives to look at the calendar, until `looked`.
  private var looking: BGTask?
  private var sleeping: (any NSObjectProtocol)?

  /// Before the app has started: iOS wants to know then who takes its background time.
  init() {
    BGTaskScheduler.shared.register(forTaskWithIdentifier: Self.calendar, using: .main) { [weak self] task in
      guard let self else { return task.setTaskCompleted(success: false) }
      self.look(task)
    }
    sleeping = NotificationCenter.default.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
      self?.askAgain()
    }
  }

  /// In no backup, and unreadable until the phone was unlocked once since it started.
  func folder() throws -> String {
    guard let folder = WidgetFolder.url, let ticks = WidgetFolder.ticks else { throw CocoaError(.fileNoSuchFile) }
    try FileManager.default.createDirectory(at: ticks, withIntermediateDirectories: true)
    try DataFolder.protect(folder)
    return folder.path
  }

  func draw(_ parts: [String]) {
    if parts.contains("look") { return WidgetCenter.shared.reloadAllTimelines() }
    for kind in Set(parts.flatMap { Self.kinds[$0] ?? [] }) { WidgetCenter.shared.reloadTimelines(ofKind: kind) }
  }

  func watch(_ news: @escaping (String) -> Void) {
    self.news = news
    let me = Unmanaged.passUnretained(self).toOpaque()
    CFNotificationCenterAddObserver(
      CFNotificationCenterGetDarwinNotifyCenter(), me,
      { _, me, _, _, _ in
        guard let me else { return }
        Unmanaged<Widgets>.fromOpaque(me).takeUnretainedValue().news?("ticks")
      }, WidgetFolder.ticked as CFString, nil, .deliverImmediately)
    if looking != nil { news("calendar") }
  }

  /// Whether a summary is awaited.
  func awaits(_ on: Bool) {
    awaited = on
    askAgain()
  }

  private func look(_ task: BGTask) {
    looking = task
    task.expirationHandler = { [weak self] in
      DispatchQueue.main.async { self?.looked(false) }
    }
    news?("calendar")
  }

  func looked(_ well: Bool = true) {
    guard let task = looking else { return }
    looking = nil
    askAgain()
    task.setTaskCompleted(success: well)
  }

  private func askAgain() {
    let request = BGAppRefreshTaskRequest(identifier: Self.calendar)
    request.earliestBeginDate = Date(timeIntervalSinceNow: awaited ? Self.soon : Self.rest)
    // Not there in a simulator, and refused when the user turned the background refresh off.
    try? BGTaskScheduler.shared.submit(request)
  }
}
