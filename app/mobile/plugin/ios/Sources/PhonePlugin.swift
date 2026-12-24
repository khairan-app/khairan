// What the app asks of iOS. Each matter has its file; this one only receives the calls.

import AVFoundation
import SwiftRs
import Tauri
import UIKit
import WebKit

struct FolderArgs: Decodable {
  let path: String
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
struct AskArgs: Decodable {
  let ask: Bool
}

struct StateAnswer: Encodable {
  let state: String
}

class PhonePlugin: Plugin {
  private let viewer = FileViewer()
  private let pdf = PdfMaker()
  private let microphone = Microphone()
  private var cover: Cover?
  private var life: Life?
  private var camera: CodeCamera?
  private weak var page: WKWebView?
  private var textSize: (any NSObjectProtocol)?

  override func load(webview: WKWebView) {
    PageView.prepare(webview)
    page = webview
    MainActor.assumeIsolated {
      cover = Cover()
      life = Life()
      camera = CodeCamera()
    }
    // Also changed from the Control Centre, over the app: the page is told (`system.svelte.ts`).
    textSize = NotificationCenter.default.addObserver(forName: UIContentSizeCategory.didChangeNotification, object: nil, queue: .main) { [weak webview] _ in
      webview?.evaluateJavaScript("window.dispatchEvent(new Event('textsizechange'))", completionHandler: nil)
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
      self.life?.changed = { awake, which in channel.send(["awake": awake, "which": which] as JsonObject) }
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
    microphone.open(args.path, lost: { how in args.channel.send(["lost": how.rawValue] as JsonObject) }) { invoke.resolve($0.fields) }
  }

  @objc public func closeMicrophone(_ invoke: Invoke) {
    microphone.close { invoke.resolve() }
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
