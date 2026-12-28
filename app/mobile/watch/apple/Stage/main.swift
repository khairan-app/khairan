// The screens of the Apple Watch on a Mac that cannot run its simulator, for developers only: `swift run WristStage <folder>`. They
// are drawn by SwiftUI at the size of a watch, out of any screen, with a made-up sound and the iPhone's simulator. It shows neither the
// system's own bars and gestures, nor what a watch does with its wrist down. One order a line: `size 208 248 36` (the last number is what
// watchOS keeps at the bottom of that watch), `face next 150 47`, `text large`, `do record`, `shot name`, `wait 2`, `say`.

import AppKit
import SwiftUI
import WidgetKit

@testable import Wrist

private struct Stage: View {
  @Bindable var model: Model
  @Bindable var look: Look
  @SwiftUI.State private var top = Top.Value()

  var body: some View {
    VStack(spacing: 0) {
      HStack(spacing: 4) {
        if !model.path.isEmpty, model.run == nil || model.left || model.above, !look.dim {
          Image(systemName: "chevron.left").font(.system(size: 12, weight: .semibold)).frame(width: 24, height: 24).background(Color.raised, in: .circle)
        }
        Text(top.title).font(.system(size: 13, weight: .medium)).foregroundStyle(top.color).lineLimit(1)
        Spacer(minLength: 0)
        if !look.dim { Text(Date(), format: .dateTime.hour(.twoDigits(amPM: .omitted)).minute(.twoDigits)).font(.system(size: 14, weight: .medium)) }
      }
      .padding(.horizontal, look.size.width * 0.1)
      .frame(height: look.size.height * 0.15, alignment: .bottom)
      Group {
        if look.controls, let run = model.run { During(model: model, run: run, controls: true) } else { WatchView(model: model) }
      }
      .padding(.horizontal, 3)
      .safeAreaPadding(.bottom, look.band)
      .frame(maxHeight: .infinity)
    }
    .foregroundStyle(Color.words)
    .onPreferenceChange(Top.self) { value in MainActor.assumeIsolated { top = value } }
    .frame(width: look.size.width, height: look.size.height)
    .background(Color.black)
    .clipShape(.rect(cornerRadius: look.size.width * 0.2))
    .environment(\.colorScheme, .dark)
    .environment(\.isLuminanceReduced, look.dim)
    .environment(\.dynamicTypeSize, look.text)
    .scrollIndicators(.never)
  }
}

@MainActor @Observable private final class Look {
  var size = CGSize(width: 162, height: 197)
  var band = 19.0
  var text = DynamicTypeSize.large
  var dim = false
  var controls = false
}

@MainActor private func play() async throws {
  let folder = URL(filePath: CommandLine.arguments.dropFirst().first ?? NSTemporaryDirectory() + "wrist-stage")
  let made = folder.appending(path: "made-up")
  try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
  let json = try Data(contentsOf: URL(filePath: #filePath).appending(path: "../../../words/words.json").standardized)
  let room = made.appending(path: "room")
  let wrist = Wrist(folder: folder, ear: MadeUpEar(made), link: MadeUpLink(made), app: "2.0.0") {
    (try? String(contentsOf: room, encoding: .utf8)).flatMap { Int($0.trimmingCharacters(in: .whitespacesAndNewlines)) } ?? 1 << 30
  }
  let choice = UserDefaults(suiteName: "app.khairan.wrist-stage")!
  choice.removePersistentDomain(forName: "app.khairan.wrist-stage")
  let model = Model(wrist: wrist, json: json, choice: choice, tap: { print("tap", $0) }, allowed: { true })
  let look = Look()
  let window = NSWindow(contentRect: NSRect(x: -3_000, y: -3_000, width: 162, height: 197), styleMask: .borderless, backing: .buffered, defer: false)
  let view = NSHostingView(rootView: Stage(model: model, look: look))
  window.contentView = view
  window.orderBack(nil)
  model.pass()

  func shot(_ name: String) throws {
    let bitmap = NSBitmapImageRep(
      bitmapDataPlanes: nil, pixelsWide: Int(look.size.width * 2), pixelsHigh: Int(look.size.height * 2), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
      colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    bitmap.size = look.size
    view.cacheDisplay(in: view.bounds, to: bitmap)
    try bitmap.representation(using: .png, properties: [:])!.write(to: folder.appending(path: "\(name).png"))
  }

  /// A widget, at its size on a watch face.
  func face(_ name: String, _ size: CGSize) throws {
    let shown = wrist.onFace
    let moment = shown.moments(Int(Date().timeIntervalSince1970))[0]
    let drawn = Group {
      switch name {
      case "next": NextFace(shown: shown, moment: moment, words: model.words)
      case "line": NextLine(shown: shown, moment: moment, words: model.words).lineLimit(1)
      case "to-do": ToDoFace(shown: shown, words: model.words)
      case "number": RoundFace(icon: "checklist", number: shown.open)
      case "record": RoundFace(icon: "mic", first: true)
      default: RoundFace(icon: "pencil")
      }
    }
    .frame(width: size.width, height: size.height).foregroundStyle(Color.words)
    let render = ImageRenderer(content: drawn.environment(\.dynamicTypeSize, look.text).environment(\.colorScheme, .dark).background(Color.black))
    render.scale = 2
    guard let image = render.cgImage else { return print("nothing drawn") }
    try NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])!.write(to: folder.appending(path: "face-\(name).png"))
  }

  for try await line in FileHandle.standardInput.bytes.lines {
    let words = line.split(separator: " ").map(String.init)
    guard let order = words.first else { continue }
    let meeting = model.state.next(Int(Date().timeIntervalSince1970))
    switch (order, words.dropFirst().first ?? "") {
    case ("size", _):
      look.size = CGSize(width: Double(words[1])!, height: Double(words[2])!)
      if words.count > 3 { look.band = Double(words[3])! }
      window.setContentSize(look.size)
    case ("text", let size): look.text = size == "largest" ? .accessibility2 : look.size.width > 190 ? .xLarge : .large
    case ("dim", let on): look.dim = on == "on"
    case ("controls", let on): look.controls = on == "on"
    case ("face", let name): try face(name, CGSize(width: Double(words[2])!, height: Double(words[3])!))
    case ("open", let page): model.opened(page)
    case ("wait", let seconds): try await Task.sleep(for: .seconds(Double(seconds)!))
    case ("battery", let left): wrist.battery(Int(left)!, charging: false)
    case ("space", _): wrist.space()
    case ("pass", _): model.pass()
    case ("shot", let name):
      try await Task.sleep(for: .milliseconds(300))
      try shot(name)
    case ("do", "before"): model.open(.before(meeting))
    case ("do", "secret"): model.open(.before(model.state.meetings?.first(where: \.secret)))
    case ("do", "microphones"): model.open(.microphones(meeting))
    case ("do", "touch"): model.open(.touch(meeting))
    case ("do", "phone"): model.ownChosen = false
    case ("do", "watch"): model.ownChosen = true
    case ("do", "start"): model.start(meeting)
    case ("do", "note"): model.startNote()
    case ("do", "finish"): model.finishNote()
    case ("do", "ask"): model.open(.ask)
    case ("do", "five"), ("do", "open"): model.ask(words[1])
    case ("do", "dictate"): model.startQuestion()
    case ("do", "send"): model.sendQuestion()
    case ("do", "answer"): if let latest = model.state.asked?.first { model.show(latest.id) }
    case ("do", "back"): model.back()
    case ("do", "home"): model.home()
    case ("do", "left"): model.left = true
    case ("do", "tick"): if let first = model.state.actions?.first { model.tick(first) }
    case ("do", let what):
      guard let run = model.run else {
        print("nothing is recorded")
        continue
      }
      switch what {
      case "mark": model.mark(run)
      case "pause": model.pause(run)
      case "resume": model.resume(run)
      case "aside": model.aside(run)
      case "stop": model.stop(run)
      default: print("unknown", what)
      }
    case ("say", _):
      print("run", model.run as Any, "seconds", wrist.seconds, "waiting", wrist.store.waiting, "near", model.near, "path", model.path)
      for kept in wrist.store.recordings { print(kept.head) }
    default: print("unknown", line)
    }
    try await Task.sleep(for: .milliseconds(150))
  }
}

setbuf(stdout, nil)
let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
Task { @MainActor in
  do { try await play() } catch { print(error) }
  exit(0)
}
app.run()
