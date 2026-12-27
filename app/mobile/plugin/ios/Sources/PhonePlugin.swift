// What the app asks of iOS. Each matter has its file; this one only receives the calls.

import AVFoundation
import SwiftRs
import Tauri
import UIKit
import WebKit

struct EncodeArgs: Decodable {
  let from: String
  let to: String
}

struct FolderArgs: Decodable {
  let path: String
}

struct PathsArgs: Decodable {
  let paths: [String]
}

struct AppearanceArgs: Decodable {
  let mode: String
}

struct SwitchArgs: Decodable {
  let on: Bool
}

struct ShareArgs: Decodable {
  let title: String
  let text: String
}

struct PdfArgs: Decodable {
  let title: String
  let html: String
}

struct TextScale: Encodable {
  let scale: Double
}

struct Transparency: Encodable {
  let less: Bool
}

struct UrlArgs: Decodable {
  let url: String
}

struct CalendarArgs: Decodable {
  let ask: Bool
  let days: Int
}

struct ChannelArgs: Decodable {
  let channel: Channel
}

struct MicrophoneArgs: Decodable {
  let path: String
  let channel: Channel
}

struct SleptArgs: Decodable {
  let which: Int
}

struct LanguageArgs: Decodable {
  let language: String
  /// The user's own, kept whatever is written.
  let own: String
}

struct FetchTextArgs: Decodable {
  let language: String
  let own: String
  let channel: Channel
}

struct WhichArgs: Decodable {
  let which: Int
}

struct AskArgs: Decodable {
  let ask: Bool
}

struct RemindersArgs: Decodable {
  let all: [ReminderArgs]
  let record: String
}

struct StateAnswer: Encodable {
  let state: String
}

struct LanguagesAnswer: Encodable {
  let languages: [WrittenLanguage]
}

class PhonePlugin: Plugin {
  private let viewer = FileViewer()
  private let pdf = PdfMaker()
  private let microphone = Microphone()
  private let texts = Texts()
  private lazy var files = FileFetch()
  private var cover: Cover?
  private var life: Life?
  private var outside: Outside?
  private let notices = Notices()
  private let widgets = Widgets()
  private let wrist = Wrist()
  private var leftToOpen: (any NSObjectProtocol)?
  private var shared: Channel?
  private var camera: CodeCamera?
  private weak var page: WKWebView?
  private var textSize: (any NSObjectProtocol)?
  private var transparency: (any NSObjectProtocol)?
  private var shape: ScreenShape?

  override func load(webview: WKWebView) {
    PageView.prepare(webview)
    page = webview
    MainActor.assumeIsolated {
      shape = ScreenShape.follow(webview)
      cover = Cover()
      life = Life()
      outside = Outside(notices)
      camera = CodeCamera()
    }
    // Also changed from the Control Centre, over the app: the page is told (`system.svelte.ts`).
    textSize = NotificationCenter.default.addObserver(forName: UIContentSizeCategory.didChangeNotification, object: nil, queue: .main) { [weak webview] _ in
      webview?.evaluateJavaScript("window.dispatchEvent(new Event('textsizechange'))", completionHandler: nil)
    }
    transparency = NotificationCenter.default.addObserver(forName: UIAccessibility.reduceTransparencyStatusDidChangeNotification, object: nil, queue: .main) { [weak webview] _ in
      webview?.evaluateJavaScript("window.dispatchEvent(new Event('transparencychange'))", completionHandler: nil)
    }
  }

  @objc public func protectFolder(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(FolderArgs.self)
    try DataFolder.protect(URL(fileURLWithPath: args.path, isDirectory: true))
    invoke.resolve()
  }

  @objc public func setAppearance(_ invoke: Invoke) throws {
    let mode = try invoke.parseArgs(AppearanceArgs.self).mode
    DispatchQueue.main.async {
      Appearance.apply(mode)
      invoke.resolve()
    }
  }

  @objc public func lightClock(_ invoke: Invoke) throws {
    let on = try invoke.parseArgs(SwitchArgs.self).on
    DispatchQueue.main.async {
      guard let screen = self.manager.viewController, let page = self.page else { return invoke.reject("no screen") }
      Appearance.lightClock(on, screen: screen, page: page)
      invoke.resolve()
    }
  }

  @objc public func hideInSwitcher(_ invoke: Invoke) throws {
    let on = try invoke.parseArgs(SwitchArgs.self).on
    DispatchQueue.main.async {
      self.cover?.wanted = on
      invoke.resolve()
    }
  }

  @objc public func thisDevice(_ invoke: Invoke) {
    DispatchQueue.main.async { invoke.resolve(ThisDevice.read()) }
  }

  @objc public func watchLife(_ invoke: Invoke) throws {
    let channel = try invoke.parseArgs(ChannelArgs.self).channel
    DispatchQueue.main.async {
      self.life?.follow { awake, which in channel.send(["awake": awake, "which": which] as JsonObject) }
      invoke.resolve()
    }
  }

  @objc public func slept(_ invoke: Invoke) throws {
    let which = try invoke.parseArgs(SleptArgs.self).which
    DispatchQueue.main.async {
      self.life?.slept(which)
      invoke.resolve()
    }
  }

  @objc public func keepScreenOn(_ invoke: Invoke) throws {
    let on = try invoke.parseArgs(SwitchArgs.self).on
    DispatchQueue.main.async {
      UIApplication.shared.isIdleTimerDisabled = on
      invoke.resolve()
    }
  }

  @objc public func encodeSound(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(EncodeArgs.self)
    DispatchQueue.global(qos: .utility).async {
      do {
        try KeptSound.encode(URL(fileURLWithPath: args.from), to: URL(fileURLWithPath: args.to))
        invoke.resolve()
      } catch {
        invoke.reject(error.localizedDescription)
      }
    }
  }

  @objc public func feel(_ invoke: Invoke) {
    DispatchQueue.main.async {
      // iOS keeps the phone still and silent as long as a microphone is open, unless it is told otherwise: for this touch only, or the
      // alerts of every app would be heard in the recording from then on.
      let session = AVAudioSession.sharedInstance()
      try? session.setAllowHapticsAndSystemSoundsDuringRecording(true)
      UIImpactFeedbackGenerator(style: .light).impactOccurred()
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { try? session.setAllowHapticsAndSystemSoundsDuringRecording(false) }
      invoke.resolve()
    }
  }

  /// iOS asks at the first connection, and tells nobody the answer.
  @objc public func localNetwork(_ invoke: Invoke) { invoke.resolve(StateAnswer(state: "unknown")) }

  @objc public func microphoneAllowed(_ invoke: Invoke) throws {
    let ask = try invoke.parseArgs(AskArgs.self).ask
    Task {
      if ask, AVAudioApplication.shared.recordPermission == .undetermined { _ = await AVAudioApplication.requestRecordPermission() }
      let state = switch AVAudioApplication.shared.recordPermission {
      case .granted: "granted"
      case .undetermined: "unknown"
      default: "denied"
      }
      invoke.resolve(StateAnswer(state: state))
    }
  }

  @objc public func openMicrophone(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(MicrophoneArgs.self)
    microphone.open(args.path, lost: { how in args.channel.send(["lost": how.rawValue] as JsonObject) }) { answer in
      LeftToAsk.answer(answer.isOpen)
      invoke.resolve(answer.fields)
    }
  }

  @objc public func watchFree(_ invoke: Invoke) throws {
    let channel = try invoke.parseArgs(ChannelArgs.self).channel
    DispatchQueue.main.async {
      self.microphone.interruption.over = { channel.send(["free": true] as JsonObject) }
      invoke.resolve()
    }
  }

  @objc public func showOutside(_ invoke: Invoke) throws {
    let what = try invoke.parseArgs(OutsideArgs.self)
    DispatchQueue.main.async {
      self.outside?.show(what)
      invoke.resolve()
    }
  }

  @objc public func hideOutside(_ invoke: Invoke) {
    DispatchQueue.main.async {
      self.outside?.hide()
      invoke.resolve()
    }
  }

  @objc public func watchAsked(_ invoke: Invoke) throws {
    let channel = try invoke.parseArgs(ChannelArgs.self).channel
    DispatchQueue.main.async {
      self.outside?.asked = { channel.send(["asked": $0] as JsonObject) }
      invoke.resolve()
    }
  }

  @objc public func notificationsAllowed(_ invoke: Invoke) throws {
    let ask = try invoke.parseArgs(AskArgs.self).ask
    Task { invoke.resolve(StateAnswer(state: await notices.state(ask: ask))) }
  }

  @objc public func notify(_ invoke: Invoke) throws {
    let what = try invoke.parseArgs(NoticeArgs.self)
    Task { @MainActor in
      do {
        try await notices.tell(what, seen: await outside?.opens(on: what) ?? false)
        invoke.resolve()
      } catch { invoke.reject(error.localizedDescription) }
    }
  }

  @objc public func takeBack(_ invoke: Invoke) throws {
    let meeting = try invoke.parseArgs(MeetingArgs.self).meeting
    notices.takeBack(meeting)
    DispatchQueue.main.async {
      self.outside?.closes(on: meeting)
      invoke.resolve()
    }
  }

  @objc public func remind(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(RemindersArgs.self)
    Task {
      do {
        try await notices.remind(args.all, record: args.record)
        invoke.resolve()
      } catch { invoke.reject(error.localizedDescription) }
    }
  }

  /// Where what was shared with the app waits, its pictures readied. Without the right to share a folder, nowhere. The system
  /// locks the phone itself: never `locked`.
  @objc public func sharedFolder(_ invoke: Invoke) {
    guard let root = ShareFolder.root else { return invoke.resolve(["path": "", "locked": false] as JsonObject) }
    // Converting a photo takes a moment: not on the screen's thread.
    DispatchQueue.global(qos: .userInitiated).async {
      do {
        try ShareFolder.protect(root)
        ShareFolder.convertPictures(root)
        invoke.resolve(["path": root.path, "locked": false] as JsonObject)
      } catch { invoke.reject(error.localizedDescription) }
    }
  }

  /// The extension of the share sheet says so to a running app; another one asks when it comes to the front.
  @objc public func watchShared(_ invoke: Invoke) throws {
    shared = try invoke.parseArgs(ChannelArgs.self).channel
    let center = CFNotificationCenterGetDarwinNotifyCenter()
    let me = Unmanaged.passUnretained(self).toOpaque()
    CFNotificationCenterRemoveObserver(center, me, CFNotificationName(ShareFolder.shared as CFString), nil)
    CFNotificationCenterAddObserver(
      center, me,
      { _, me, _, _, _ in
        guard let me else { return }
        Unmanaged<PhonePlugin>.fromOpaque(me).takeUnretainedValue().shared?.send([:] as JsonObject)
      }, ShareFolder.shared as CFString, nil, .deliverImmediately)
    invoke.resolve()
  }

  @objc public func watchOpened(_ invoke: Invoke) throws {
    let channel = try invoke.parseArgs(ChannelArgs.self).channel
    DispatchQueue.main.async {
      self.notices.watch { open, meeting in channel.send(["open": open, "id": meeting] as JsonObject) }
      let look = {
        guard let left = LeftToOpen.take() else { return }
        var what: JsonObject = ["open": left.open]
        if let id = left.id { what["id"] = id }
        channel.send(what)
      }
      if let old = self.leftToOpen { NotificationCenter.default.removeObserver(old) }
      self.leftToOpen = NotificationCenter.default.addObserver(forName: LeftToOpen.left, object: nil, queue: .main) { _ in look() }
      look()
      invoke.resolve()
    }
  }

  @objc public func widgetsFolder(_ invoke: Invoke) {
    do { invoke.resolve(FolderAnswer(path: try widgets.folder())) } catch { invoke.reject(error.localizedDescription) }
  }

  @objc public func drawWidgets(_ invoke: Invoke) throws {
    widgets.draw(try invoke.parseArgs(PartsArgs.self).parts)
    invoke.resolve()
  }

  @objc public func watchWidgets(_ invoke: Invoke) throws {
    let channel = try invoke.parseArgs(ChannelArgs.self).channel
    DispatchQueue.main.async {
      self.widgets.watch { news in channel.send(["news": news] as JsonObject) }
      invoke.resolve()
    }
  }

  @objc public func watchWrist(_ invoke: Invoke) throws {
    wrist.watch(try invoke.parseArgs(ChannelArgs.self).channel)
    invoke.resolve()
  }

  @objc public func answerWrist(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(WristAnswerArgs.self)
    wrist.answer(args.which, args.text)
    invoke.resolve()
  }

  @objc public func tellWrist(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(WristToldArgs.self)
    wrist.tell(args.text, args.face)
    invoke.resolve()
  }

  @objc public func watch(_ invoke: Invoke) {
    invoke.resolve(wrist.now())
  }

  @objc public func awaits(_ invoke: Invoke) throws {
    let on = try invoke.parseArgs(SwitchArgs.self).on
    DispatchQueue.main.async {
      self.widgets.awaits(on)
      invoke.resolve()
    }
  }

  @objc public func looked(_ invoke: Invoke) {
    DispatchQueue.main.async {
      self.widgets.looked()
      invoke.resolve()
    }
  }

  /// What the page waits to do is done as if the user had just touched it: iOS opens the camera and the keyboard for a touch
  /// only, and this one was on a widget. A script of the app counts as a touch for the camera. The keyboard comes too in a page
  /// that has the focus and was just shown.
  @objc public func asTouched(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard let page = self.page else { return invoke.resolve() }
      page.becomeFirstResponder()
      page.isHidden = true
      DispatchQueue.main.async {
        page.isHidden = false
        DispatchQueue.main.async {
          page.evaluateJavaScript("window.dispatchEvent(new Event('astouched'))", completionHandler: nil)
          invoke.resolve()
        }
      }
    }
  }

  @objc public func closeMicrophone(_ invoke: Invoke) {
    microphone.close { invoke.resolve() }
  }

  /// What the app may still write, what iOS can throw away for it included, when it says; and the memory of the phone.
  @objc public func room(_ invoke: Invoke) {
    let home = URL(fileURLWithPath: NSHomeDirectory())
    let free = try? home.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]).volumeAvailableCapacityForImportantUsage
    var answer: JsonObject = ["memory": Int64(ProcessInfo.processInfo.physicalMemory)]
    if let free { answer["free"] = max(0, free) }
    invoke.resolve(answer)
  }

  @objc public func network(_ invoke: Invoke) {
    Task { invoke.resolve(["costs": await NetworkCost.isCounted()]) }
  }

  @objc public func fetchFile(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(FetchArgs.self)
    let channel = try invoke.parseArgs(ChannelArgs.self).channel
    files.fetch(args, progress: { done, total, waits in channel.send(["done": done, "total": total, "waits": waits] as JsonObject) }) {
      switch $0 {
      case .success(let path): invoke.resolve(["path": path])
      case .failure(let why): invoke.reject(why.localizedDescription)
      }
    }
  }

  @objc public func stopFetch(_ invoke: Invoke) throws {
    files.stop(try invoke.parseArgs(FolderArgs.self).path)
    invoke.resolve()
  }

  @objc public func textState(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(LanguageArgs.self)
    Task { invoke.resolve(StateAnswer(state: await PhoneText.state(args.language, kept: await texts.written + [args.own]))) }
  }

  @objc public func textLanguages(_ invoke: Invoke) throws {
    Task { invoke.resolve(LanguagesAnswer(languages: await PhoneText.languages())) }
  }

  @objc public func fetchText(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(FetchTextArgs.self)
    Task {
      do {
        try await PhoneText.fetch(args.language, kept: await texts.written + [args.own]) { args.channel.send(["done": $0] as JsonObject) }
        invoke.resolve()
      } catch { invoke.reject(error.localizedDescription) }
    }
  }

  @objc public func openText(_ invoke: Invoke) throws {
    let work = try invoke.parseArgs(ListenArgs.self)
    let channel = try invoke.parseArgs(ChannelArgs.self).channel
    Task {
      do {
        let listening = try await PhoneText.listen(work) { words, until in
          let words = words.map { ["t0": $0.t0, "t1": $0.t1, "text": $0.text] as JsonObject }
          channel.send(["words": words, "until": until] as JsonObject)
        }
        await texts.add(listening, in: work.language, as: work.which)
        invoke.resolve()
      } catch { invoke.reject(error.localizedDescription) }
    }
  }

  @objc public func goOnText(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(GoOnArgs.self)
    texts.use(args.which, invoke) { try await $0.goOn(to: args.to, silence: args.silence) }
  }

  @objc public func finishText(_ invoke: Invoke) throws {
    texts.use(try invoke.parseArgs(WhichArgs.self).which, invoke) { try await $0.finish() }
  }

  @objc public func closeText(_ invoke: Invoke) throws {
    let which = try invoke.parseArgs(WhichArgs.self).which
    Task {
      await texts.close(which)
      invoke.resolve()
    }
  }

  @objc public func startScan(_ invoke: Invoke) throws {
    let channel = try invoke.parseArgs(ChannelArgs.self).channel
    Task { @MainActor in
      guard let camera, let page else { return invoke.reject("no screen") }
      let state = await camera.start(behind: page) { text in channel.send(["text": text] as JsonObject) }
      invoke.resolve(StateAnswer(state: state))
    }
  }

  @objc public func stopScan(_ invoke: Invoke) {
    DispatchQueue.main.async {
      self.camera?.stop()
      invoke.resolve()
    }
  }

  /// The size of the system's text, 1 as the phone was sold.
  @objc public func textScale(_ invoke: Invoke) {
    DispatchQueue.main.async {
      invoke.resolve(TextScale(scale: Double(UIFontMetrics(forTextStyle: .body).scaledValue(for: 16)) / 16))
    }
  }

  /// « Reduce Transparency » is on. WebKit has nothing that tells the page.
  @objc public func lessTransparency(_ invoke: Invoke) {
    DispatchQueue.main.async {
      invoke.resolve(Transparency(less: UIAccessibility.isReduceTransparencyEnabled))
    }
  }

  /// The fold of the screen and what the system keeps of it, in points of the page.
  @objc public func screenShape(_ invoke: Invoke) {
    DispatchQueue.main.async {
      MainActor.assumeIsolated { invoke.resolve(self.shape?.now ?? Shape()) }
    }
  }

  /// iOS keeps its keyboard while the phone is folded.
  @objc public func showKeyboard(_ invoke: Invoke) { invoke.resolve() }

  /// iOS has no way to leave an app, and asks for none.
  @objc public func leaveApp(_ invoke: Invoke) { invoke.resolve() }

  @objc public func sharePdf(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PdfArgs.self)
    DispatchQueue.main.async {
      self.pdf.make(title: args.title, html: args.html) { made in
        guard let screen = self.manager.viewController else { return invoke.reject("no screen") }
        switch made {
        case .success(let file):
          ShareSheet.show(file: file, from: screen)
          invoke.resolve()
        case .failure(let error):
          invoke.reject(error.localizedDescription)
        }
      }
    }
  }

  @objc public func shareText(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(ShareArgs.self)
    DispatchQueue.main.async {
      guard let screen = self.manager.viewController else { return invoke.reject("no screen") }
      ShareSheet.show(title: args.title, text: args.text, from: screen)
      invoke.resolve()
    }
  }

  @objc public func openFile(_ invoke: Invoke) throws {
    let path = try invoke.parseArgs(FolderArgs.self).path
    DispatchQueue.main.async {
      guard let screen = self.manager.viewController else { return invoke.reject("no screen") }
      self.viewer.show(URL(fileURLWithPath: path), from: screen)
      invoke.resolve()
    }
  }

  /// The copy goes once the sheet is closed.
  @objc public func shareFile(_ invoke: Invoke) throws {
    let path = try invoke.parseArgs(FolderArgs.self).path
    DispatchQueue.main.async {
      guard let screen = self.manager.viewController else { return invoke.reject("no screen") }
      ShareSheet.show(file: URL(fileURLWithPath: path), from: screen)
      invoke.resolve()
    }
  }

  /// The same for several files, removed together once the sheet is closed.
  @objc public func shareFiles(_ invoke: Invoke) throws {
    let paths = try invoke.parseArgs(PathsArgs.self).paths
    DispatchQueue.main.async {
      guard let screen = self.manager.viewController else { return invoke.reject("no screen") }
      ShareSheet.show(files: paths.map { URL(fileURLWithPath: $0) }, from: screen)
      invoke.resolve()
    }
  }

  @objc public func openUrl(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(UrlArgs.self)
    guard let url = URL(string: args.url) else { return invoke.reject("invalid address") }
    DispatchQueue.main.async {
      UIApplication.shared.open(url) { done in done ? invoke.resolve() : invoke.reject("no app opens it") }
    }
  }

  @objc public func openSettings(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard let url = URL(string: UIApplication.openSettingsURLString) else { return invoke.reject("no settings") }
      UIApplication.shared.open(url) { _ in invoke.resolve() }
    }
  }

  @objc public func calendar(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(CalendarArgs.self)
    Task {
      invoke.resolve(await PhoneCalendar.read(ask: args.ask, days: args.days))
    }
  }
}

@_cdecl("init_plugin_phone")
func initPlugin() -> Plugin {
  PhonePlugin()
}
