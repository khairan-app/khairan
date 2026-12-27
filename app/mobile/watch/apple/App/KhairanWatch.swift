// Khairan on an Apple Watch. A small app of its own: no core, no database, no account, no network; it only speaks to the iPhone it is
// paired with (`docs/contracts.md` §12).

import AVFoundation
import SwiftUI
import UserNotifications
import WatchKit
import WidgetKit

@main struct KhairanWatch: App {
  @WKApplicationDelegateAdaptor private var watch: TheWatch
  @Environment(\.scenePhase) private var phase

  var body: some Scene {
    WindowGroup { WatchView(model: watch.model).onOpenURL { watch.model.opened($0.host() ?? "") } }
      .onChange(of: phase) { if phase == .active { watch.model.pass() } }
  }
}

@MainActor final class TheWatch: NSObject, WKApplicationDelegate, UNUserNotificationCenterDelegate {
  let model: Model
  private let link: any Link
  private var checks: Timer?

  override init() {
    let folder = URL.applicationSupportDirectory.appending(path: "wrist")
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let (ear, link) = Parts.make(folder)
    self.link = link
    let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
    let wrist = Wrist(folder: folder, ear: ear, link: link, app: version, free: { TheWatch.free(folder) })
    let json = Bundle.main.url(forResource: "words", withExtension: "json").flatMap { try? Data(contentsOf: $0) } ?? Data()
    model = Model(wrist: wrist, json: json, tap: TheWatch.tap) { await AVAudioApplication.requestRecordPermission() }
    super.init()
    (link as? PhoneLink)?.follow(wrist) { [model] in model.pass() }
    model.draws = { shown in
      try? FaceFile.write(shown)
      WidgetCenter.shared.reloadAllTimelines()
    }
    UNUserNotificationCenter.current().delegate = self
  }

  func applicationDidFinishLaunching() {
    WKInterfaceDevice.current().isBatteryMonitoringEnabled = true
    // While it records, the app goes on with the wrist down: so does this.
    checks = Timer.scheduledTimer(withTimeInterval: 30, repeats: true) { [model] _ in
      MainActor.assumeIsolated {
        let device = WKInterfaceDevice.current()
        let waiting = model.wrist.store.waiting
        guard model.wrist.run?.own == true || model.wrist.saying != nil else {
          // What stopped on its way leaves again.
          if waiting.any { model.pass() }
          return
        }
        if device.batteryLevel >= 0 { model.wrist.battery(Int(device.batteryLevel * 100), charging: device.batteryState == .charging) }
        model.wrist.space()
        model.pass()
      }
    }
  }

  /// The iPhone sent something while the app was away.
  func handle(_ tasks: Set<WKRefreshBackgroundTask>) {
    Task {
      await model.wrist.pass()
      for task in tasks { task.setTaskCompletedWithSnapshot(false) }
    }
  }

  /// A notification of the iPhone, touched on the wrist: « Avant » for the meeting of a reminder, its page for an answer.
  nonisolated func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void
  ) {
    let about = response.notification.request.content.userInfo
    let reminder = Reminder(id: about["meeting"] as? String ?? "", at: about["at"] as? Int ?? 0)
    if about["reminder"] as? Bool == true {
      Task { @MainActor in model.opened("record", reminder) }
    } else if let question = TheWatch.answered(about) {
      Task { @MainActor in model.opened(answer: question) }
    }
    done()
  }

  /// The app is on the screen, on another page than the one of the question: the iPhone says nothing when that one is open.
  nonisolated func userNotificationCenter(
    _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
    withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
  ) {
    done(TheWatch.answered(notification.request.content.userInfo) == nil ? [] : .banner)
  }

  /// The question whose answer a notification of the iPhone tells of: `answer:<question>:<where it was asked>`.
  nonisolated private static func answered(_ about: [AnyHashable: Any]) -> String? {
    let parts = (about["meeting"] as? String ?? "").split(separator: ":").map(String.init)
    return parts.count > 2 && parts[0] == "answer" ? parts[1] : nil
  }

  private static func tap(_ tap: Tap) { WKInterfaceDevice.current().play(tap == .light ? .click : .notification) }

  nonisolated private static func free(_ folder: URL) -> Int {
    var here = folder
    here.removeAllCachedResourceValues()
    return (try? here.resourceValues(forKeys: [.volumeAvailableCapacityKey]))?.volumeAvailableCapacity ?? .max
  }
}
