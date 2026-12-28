// A meeting being recorded, with the watch's microphone or the phone's: 64 to 70 and 92 of the mockups.

import SwiftUI

struct During: View {
  let model: Model
  let run: Run
  /// The controls, on a Mac: a watch turns its crown.
  var controls = false

  var body: some View {
    if let marked = model.marked {
      VStack(spacing: 6) {
        Seal(icon: "flag", size: 64)
        Line(model.words["marked"], 17, .semibold)
        Line(model.words.say("marked_at", ["time": model.words.clock(marked)]), 14, .regular, .soft)
          .accessibilityLabel(model.words.say("marked_at", ["time": model.words.spoken(marked)]))
      }
      .frame(maxWidth: .infinity, maxHeight: .infinity)
    } else if model.low {
      VStack {
        Spacer(minLength: 0)
        Line(model.words["battery"], 13, .regular, .amber).multilineTextAlignment(.center)
        Spacer(minLength: 0)
        Bottom(words: model.words["ok"], quiet: true) { model.readLow() }
      }
      .padding(.horizontal, 6)
      .toTheBottom()
    } else if run.paused != nil {
      Paused(model: model, run: run)
    } else {
      #if os(watchOS)
        NavigationStack {
          TabView {
            Recording(model: model, run: run)
            Controls(model: model, run: run)
          }
          .tabViewStyle(.verticalPage)
          .toolbar { ToolbarItem(placement: .topBarLeading) { Button("", systemImage: "chevron.left") { model.left = true }.accessibilityLabel(model.words["cancel"]) } }
        }
      #else
        if controls { Controls(model: model, run: run) } else { Recording(model: model, run: run) }
      #endif
    }
  }
}

private struct Recording: View {
  let model: Model
  let run: Run
  @Environment(\.dynamicTypeSize) private var text

  var body: some View {
    let words = model.words
    VStack(spacing: 2) {
      Spacer(minLength: 0)
      if !run.own, !model.near {
        // What matters least gives way on a small watch or with large words.
        ViewThatFits(in: .vertical) {
          away(words, all: true, marks: true)
          away(words, all: false, marks: true)
          away(words, all: false, marks: false)
        }
      } else {
        HStack(spacing: 4) {
          if run.secret { Image(systemName: "lock").sized(13, .medium) }
          Line(run.shown(words), 15, .medium, lines: 2).fitted()
        }
        TimelineView(.periodic(from: .now, by: 0.125)) { _ in
          VStack(spacing: 4) {
            Line(words.clock(model.wrist.seconds), 42, .light, lines: 1).monospacedDigit().minimumScaleFactor(0.6)
              .accessibilityLabel(words.spoken(model.wrist.seconds))
            if run.aside {
              Line(words["aside_on"], 13, .medium, .amber)
            } else if run.own {
              Wave(levels: model.wrist.levels, color: .live).frame(height: 28).padding(.horizontal, 12)
            } else if !text.isAccessibilitySize {
              // The page of the controls says it too.
              Line(words["with_mic_phone"], 13, .regular, .soft)
            }
          }
        }
      }
      Spacer(minLength: 0)
      Bottom(words: words["mark"], icon: "flag") { model.mark(run) }.primary()
    }
    .padding(.horizontal, 6)
    .toTheBottom()
    .top("● " + words["recording"], .liveWords)
  }

  private func away(_ words: Words, all: Bool, marks: Bool) -> some View {
    VStack(spacing: 2) {
      Line(words["away"], 15, .semibold).fitted()
      if all { Line(words["goes_on"], 13, .regular, .soft) }
      TimelineView(.periodic(from: .now, by: 5)) { _ in Line(words.long(model.wrist.seconds), 28, .light, .dim, lines: 1) }
      if marks { Line(words["marks_later"], 13, .regular, .soft) }
    }
    .multilineTextAlignment(.center)
    .fixedSize(horizontal: false, vertical: true)
  }
}

extension View {
  /// The double tap of two fingers marks the moment. It never starts nor stops anything.
  fileprivate func primary() -> some View {
    #if os(watchOS)
      handGestureShortcut(.primaryAction)
    #else
      self
    #endif
  }
}

private struct Controls: View {
  let model: Model
  let run: Run

  var body: some View {
    let words = model.words
    VStack(spacing: 6) {
      HStack(spacing: 8) {
        control("pause.fill", words["pause"], .amber, Color(0x3B2F1B)) { model.pause(run) }
        control("stop.fill", words["stop"], Color(0xFF9DA2), Color(0x3E2023)) { model.stop(run) }
      }
      TimelineView(.periodic(from: .now, by: 20)) { _ in
        HStack(spacing: 8) {
          control("hand.raised", words["aside"], run.aside ? .black : .words, run.aside ? .amber : .raised) { model.aside(run) }.frame(maxWidth: model.mayAsk ? .infinity : 84)
          if model.mayAsk { control("sparkles", words["ask"], .green, Color(0x17302A)) { model.open(.ask) } }
        }
      }
      Line(words[run.own ? "with_mic_watch" : "with_mic_phone"], 13, .regular, .soft, lines: 1).minimumScaleFactor(0.8)
    }
    .disabled(model.busy)
    .padding(.horizontal, 4)
    .frame(maxHeight: .infinity)
    .top("● " + words["recording"], .liveWords)
  }

  /// Its word is under it, and part of what is touched.
  private func control(_ icon: String, _ words: String, _ color: Color, _ on: Color, _ touched: @escaping () -> Void) -> some View {
    Button(action: touched) {
      VStack(spacing: 1) {
        Image(systemName: icon).sized(17, .medium).foregroundStyle(color).frame(maxWidth: .infinity, minHeight: 40).background(on, in: .capsule)
        // Never under its usual size: « Demander » is the longest.
        Line(words, 13, lines: 1).minimumScaleFactor(0.67)
      }
      .contentShape(.rect)
    }
    .buttonStyle(Pressed())
    .accessibilityLabel(words)
  }
}

/// By the user, or because something took the microphone, 68: only the user goes on.
private struct Paused: View {
  let model: Model
  let run: Run

  var body: some View {
    let words = model.words
    let cut = run.paused == "user" ? nil : run.paused
    VStack(spacing: 2) {
      Spacer(minLength: 0)
      Line(cut.map(words.cut) ?? run.shown(words), 15, .semibold, lines: 3).fitted().layoutPriority(1)
      if cut != nil { Line(words["is_kept"], 13, .regular, .soft, lines: 1).fitted() }
      Line(words.clock(model.wrist.seconds), 32, .light, .amber, lines: 1).monospacedDigit().minimumScaleFactor(0.5)
        .accessibilityLabel(words.spoken(model.wrist.seconds))
      Spacer(minLength: 0)
      HStack(spacing: 6) {
        Bottom(words: words["resume"]) { model.resume(run) }
        Button { model.stop(run) } label: {
          Image(systemName: "stop.fill").font(.system(size: 16)).foregroundStyle(Color(0xFF9DA2)).frame(width: 44, height: 44).background(Color(0x3E2023), in: .circle)
        }
        .buttonStyle(Pressed())
        .accessibilityLabel(words["stop"])
      }
      .disabled(model.busy)
    }
    .padding(.horizontal, 6)
    .toTheBottom()
    .top(words["paused"], .amber)
  }
}

/// The wrist is down, 67: the minutes, in grey.
struct Dim: View {
  let model: Model
  let run: Run

  var body: some View {
    TimelineView(.everyMinute) { _ in
      VStack(spacing: 10) {
        Circle().fill(run.paused == nil ? Color(0xB04A4F) : Color(0x8F6C34)).frame(width: 9, height: 9)
        Line(model.words.long(model.wrist.seconds), 34, .light, .dim, lines: 1).minimumScaleFactor(0.6)
        if run.paused != nil { Line(model.words["paused"], 14, .regular, .dim) }
      }
      .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
  }
}
