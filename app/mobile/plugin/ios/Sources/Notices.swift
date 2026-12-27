// The notifications told once: short enough for any wrist, and nothing in them needs a button.

import UserNotifications

struct NoticeArgs: Decodable {
  let title: String
  let body: String
  let meeting: String
  /// A touch opens « Avant » for that meeting; empty, for the one of this hour.
  var before: String?
  var sound: Bool?
  /// Seconds the system waits before it shows it, even with the app gone. The next one about the meeting comes instead.
  var after: Double?
  /// What the island shows of an answer.
  var glimpse: GlimpseArgs?
}

struct GlimpseArgs: Decodable {
  let text: String
  var said: String?
}

/// Each by the `meeting` it was told with.
struct TakenBackArgs: Decodable {
  let all: [String]
}

struct ReminderArgs: Decodable {
  let id: String
  /// Milliseconds since 1970.
  let at: Double
  let title: String
  let body: String
}

final class Notices: NSObject, UNUserNotificationCenterDelegate {
  /// Minutes before a meeting.
  private static let before = 5
  private var center: UNUserNotificationCenter { .current() }
  /// Told what a notification that was touched opens, and for which meeting.
  private var opened: ((String, String) -> Void)?
  private var early: (String, String)?

  override init() {
    super.init()
    center.delegate = self
  }

  func watch(_ opened: @escaping (String, String) -> Void) {
    self.opened = opened
    if let early { opened(early.0, early.1) }
    early = nil
  }

  func state(ask: Bool) async -> String {
    var now = await center.notificationSettings().authorizationStatus
    if ask, now == .notDetermined {
      _ = try? await center.requestAuthorization(options: [.alert, .sound])
      now = await center.notificationSettings().authorizationStatus
    }
    return switch now {
    case .authorized, .provisional, .ephemeral: "granted"
    case .notDetermined: "unknown"
    default: "denied"
    }
  }

  /// `seen`: the island has just said it. It is only left in the list, for who was not looking.
  func tell(_ what: NoticeArgs, seen: Bool = false) async throws {
    let made = content(what.title, what.body, what.before ?? what.meeting, what.before != nil)
    if what.sound == true { made.sound = .default }
    if seen { made.interruptionLevel = .passive }
    // By another name: iOS takes back at once the one it shows when another is left with it under the same.
    let later = "later \(what.meeting)"
    center.removePendingNotificationRequests(withIdentifiers: [later])
    guard let after = what.after, after > 0 else {
      return try await center.add(UNNotificationRequest(identifier: "now \(what.meeting)", content: made, trigger: nil))
    }
    try await center.add(UNNotificationRequest(identifier: later, content: made, trigger: UNTimeIntervalNotificationTrigger(timeInterval: after, repeats: false)))
  }

  func takeBack(_ all: [String]) {
    let later = all.map { "later \($0)" }
    center.removePendingNotificationRequests(withIdentifiers: later)
    center.removeDeliveredNotifications(withIdentifiers: later + all.map { "now \($0)" })
  }

  /// The user knows that nothing is being recorded: what is said of a pause, or left with iOS to be said, goes.
  func nothingIsPaused() {
    Task {
      let all = await center.pendingNotificationRequests() + center.deliveredNotifications().map(\.request)
      let later = all.map(\.identifier).filter { $0.hasPrefix("later ") }
      takeBack(later.map { String($0.dropFirst("later ".count)) })
    }
  }

  /// The reminders to come: these, and no other.
  func remind(_ all: [ReminderArgs], record: String) async throws {
    // It opens « Avant », on the phone or on the watch that shows the reminder, and starts nothing.
    let button = UNNotificationAction(identifier: "record", title: record, options: .foreground, icon: UNNotificationActionIcon(systemImageName: "mic"))
    center.setNotificationCategories([UNNotificationCategory(identifier: "reminder", actions: [button], intentIdentifiers: [])])
    let kept = await center.pendingNotificationRequests().map(\.identifier).filter { $0.hasPrefix("before ") }
    center.removePendingNotificationRequests(withIdentifiers: kept)
    for one in all {
      let wait = one.at / 1000 - Double(Self.before * 60) - Date().timeIntervalSince1970
      guard wait > 0 else { continue }
      let text = content(one.title.replacingOccurrences(of: "{n}", with: String(Self.before)), one.body, one.id, true, at: Int(one.at / 1000))
      let trigger = UNTimeIntervalNotificationTrigger(timeInterval: wait, repeats: false)
      try await center.add(UNNotificationRequest(identifier: "before \(one.id)", content: text, trigger: trigger))
    }
  }

  /// Without a sound: a meeting may be going on. The phone and the wrist vibrate by their own settings.
  private func content(_ title: String, _ body: String, _ meeting: String, _ reminder: Bool, at: Int = 0) -> UNMutableNotificationContent {
    let made = UNMutableNotificationContent()
    made.title = title
    made.body = body
    made.userInfo = ["meeting": meeting, "reminder": reminder, "at": at]
    if at > 0 { made.categoryIdentifier = "reminder" }
    return made
  }

  // The forms with a function to call when done, never the `async` ones: those answer from another thread than the main
  // one, and UIKit then ends the app when a notification is touched.

  /// Khairan is on the screen, which says it already. A sound comes with what it is for.
  func userNotificationCenter(
    _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
    withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
  ) {
    let one = notification.request
    done(one.content.sound != nil ? [.banner, .sound] : one.identifier.hasPrefix("before ") ? [.banner] : [])
  }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void
  ) {
    let info = response.notification.request.content.userInfo
    let reminder = info["reminder"] as? Bool ?? false
    DispatchQueue.main.async {
      if let meeting = info["meeting"] as? String {
        let open = reminder ? "before" : "meeting"
        if let opened = self.opened { opened(open, meeting) } else { self.early = (open, meeting) }
      }
      done()
    }
  }
}
