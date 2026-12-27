// The recording on the Dynamic Island, the lock screen and the Smart Stack of a watch, and the answer the island opens on. It
// draws what the app gives it.

import ActivityKit
import AppIntents
import SwiftUI
import WidgetKit

typealias Shown = RecordingAttributes.ContentState

extension Color {
  static let live = Color(red: 1, green: 0.51, blue: 0.51)
  static let wait = Color(red: 1, green: 0.72, blue: 0.3)
  static let leaf = Color(red: 0.55, green: 0.84, blue: 0.72)
  static let stop = Color(red: 0.8, green: 0.2, blue: 0.23)
  static let green = Color(red: 0.13, green: 0.45, blue: 0.34)
}

extension Shown {
  var tint: Color {
    switch stage {
    case "recording": .live
    case "writing": .leaf
    default: .wait
    }
  }

  var symbol: String {
    switch stage {
    case "recording": "microphone"
    case "writing": "waveform"
    default: "pause"
    }
  }

  var hasKeys: Bool { stage == "recording" || stage == "paused" }

  /// Where a touch leads. `nil`: to where the app is.
  var leads: URL? { answer.flatMap { address("meeting", $0.meeting) } }

  var clock: String {
    let s = Int(recorded)
    let end = String(format: "%02d:%02d", s % 3600 / 60, s % 60)
    return s < 3600 ? end : "\(s / 3600):\(end)"
  }
}

struct Clock: View {
  let shown: Shown
  let stale: Bool
  let font: Font

  var body: some View {
    // A clock that runs by itself takes all the width there is: these figures, never drawn, say how much it needs.
    Text(verbatim: shown.recorded < 3300 ? "00:00" : "0:00:00").hidden()
      .overlay(alignment: .trailing) {
        // It says nothing true once the app is gone.
        if shown.stage == "recording", !stale {
          Text(timerInterval: shown.since...shown.since.addingTimeInterval(24 * 3600), countsDown: false)
        } else {
          Text(shown.clock)
        }
      }
      .font(font)
      .monospacedDigit()
      .foregroundStyle(stale ? Color.wait : shown.tint)
      .multilineTextAlignment(.trailing)
      .lineLimit(1)
      .minimumScaleFactor(0.5)
      .fixedSize()
  }
}

struct Progress: View {
  let shown: Shown

  var body: some View {
    ZStack {
      Circle().stroke(Color.leaf.opacity(0.28), lineWidth: 2.5)
      Circle().trim(from: 0, to: max(0.04, shown.share ?? 0)).stroke(Color.leaf, style: .init(lineWidth: 2.5, lineCap: .round)).rotationEffect(.degrees(-90))
    }
    .frame(width: 16, height: 16)
  }
}

/// The last levels heard. Nothing moves when nothing is heard.
struct Bars: View {
  static let most = 44
  let bars: [Int]
  var height: CGFloat = 24

  var body: some View {
    HStack(spacing: 0) {
      ForEach(0..<Self.most, id: \.self) { i in
        let at = i - (Self.most - bars.count)
        Capsule().fill(Color.live.opacity(at < 0 ? 0.35 : 1)).frame(height: at < 0 ? 2 : max(2, CGFloat(bars[at]) / 100 * height)).frame(width: 3).frame(maxWidth: .infinity)
      }
    }
    .frame(height: height)
    .accessibilityHidden(true)
  }
}

struct Key<I: AppIntent>: View {
  let name: String
  let ink: Color
  let intent: I

  var body: some View {
    Button(intent: intent) {
      Text(name).font(.system(size: 15, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.7).frame(maxWidth: .infinity, minHeight: 22)
    }
    .buttonStyle(.borderedProminent)
    .buttonBorderShape(.capsule)
    .tint(ink)
    .foregroundStyle(.white)
  }
}

struct Keys: View {
  let shown: Shown

  var body: some View {
    HStack(spacing: 9) {
      if shown.stage == "recording" {
        Key(name: shown.mark, ink: .white.opacity(0.2), intent: MarkMoment())
        Key(name: shown.pause, ink: .white.opacity(0.2), intent: PauseRecording())
        Key(name: shown.stop, ink: .stop, intent: StopRecording())
      } else if shown.stage == "paused" {
        Key(name: shown.resume, ink: .green, intent: ResumeRecording())
        Key(name: shown.stop, ink: .stop, intent: StopRecording())
      }
    }
  }
}

struct Name: View {
  let shown: Shown
  let stale: Bool

  var body: some View {
    VStack(alignment: .leading, spacing: 2) {
      Text(shown.title).font(.system(size: 17, weight: .semibold)).foregroundStyle(.white).lineLimit(2).minimumScaleFactor(0.8).fixedSize(horizontal: false, vertical: true)
      HStack(spacing: 6) {
        if let answer = shown.answer, !stale {
          // Anybody may read a locked screen: neither the question nor its answer.
          Image(systemName: "sparkles").font(.system(size: 13)).foregroundStyle(Color.leaf)
          Text(answer.ready).font(.system(size: 14, weight: .medium)).foregroundStyle(Color.leaf).lineLimit(1)
        } else {
          if shown.stage == "recording", !stale { Circle().fill(Color.live).frame(width: 7, height: 7) }
          Text(stale ? shown.gone : shown.line).font(.system(size: 14)).foregroundStyle(.white.opacity(0.75)).lineLimit(stale ? 2 : 1)
        }
      }
    }
  }
}

struct Whole: View {
  @Environment(\.activityFamily) private var family
  let shown: Shown
  let stale: Bool

  var body: some View {
    if family == .small { small } else { large }
  }

  private var small: some View {
    VStack(alignment: .leading, spacing: 6) {
      HStack {
        Text(shown.title).font(.headline).foregroundStyle(.white).lineLimit(1)
        Spacer(minLength: 4)
        Clock(shown: shown, stale: stale, font: .headline)
      }
      if stale {
        Text(shown.gone).font(.footnote).foregroundStyle(.white.opacity(0.75)).lineLimit(2)
      } else if shown.stage == "recording" {
        HStack(spacing: 6) {
          Key(name: shown.mark, ink: .white.opacity(0.2), intent: MarkMoment())
          Key(name: shown.pause, ink: .white.opacity(0.2), intent: PauseRecording())
        }
      } else {
        Text(shown.line).font(.footnote).foregroundStyle(.white.opacity(0.75)).lineLimit(1)
      }
    }
    .padding(10)
  }

  /// iOS cuts what goes beyond 160 points: the bars go before the title is cut.
  private var large: some View {
    ViewThatFits(in: .vertical) {
      card(bars: true)
      card(bars: false)
    }
    .frame(maxHeight: 160)
  }

  private func card(bars: Bool) -> some View {
    VStack(spacing: 12) {
      HStack(spacing: 12) {
        Image("Leaf").resizable().frame(width: 44, height: 44).clipShape(.rect(cornerRadius: 11))
        Name(shown: shown, stale: stale)
        Spacer(minLength: 6)
        if shown.stage == "writing" { Progress(shown: shown) } else { Clock(shown: shown, stale: stale, font: .system(size: 29)) }
      }
      if !stale {
        if bars, shown.stage == "recording" { Bars(bars: shown.bars) }
        if shown.stage == "writing" { ProgressView(value: shown.share ?? 0).tint(.leaf) }
        Keys(shown: shown)
      }
    }
    .padding(.horizontal, 16)
    .padding(.vertical, 14)
  }
}

/// Under the camera of the open island. iOS gives the whole of it 160 points and cuts what goes beyond.
struct Below: View {
  let shown: Shown
  let stale: Bool

  var body: some View {
    // The largest text with which every button is whole.
    ViewThatFits(in: .vertical) {
      parts.dynamicTypeSize(...DynamicTypeSize.accessibility1)
      parts.dynamicTypeSize(...DynamicTypeSize.xxxLarge)
      parts.dynamicTypeSize(...DynamicTypeSize.xxLarge)
      parts.dynamicTypeSize(...DynamicTypeSize.xLarge)
      parts.dynamicTypeSize(...DynamicTypeSize.large)
    }
    .frame(maxHeight: 88)
  }

  private var parts: some View {
    VStack(alignment: .leading, spacing: 7) {
      VStack(alignment: .leading, spacing: 1) {
        Text(shown.title).font(.headline).foregroundStyle(.white)
          .lineLimit(shown.hasKeys ? 1 : 2).minimumScaleFactor(0.8)
        HStack(spacing: 6) {
          if shown.stage == "recording", !stale { Circle().fill(Color.live).frame(width: 7, height: 7) }
          Text(stale ? shown.gone : shown.line).font(.subheadline).foregroundStyle(.white.opacity(0.75)).lineLimit(stale ? 3 : 1).layoutPriority(1)
          if !stale, shown.stage == "recording" { Bars(bars: shown.bars, height: 16).padding(.leading, 6) }
        }
      }
      if !stale {
        if shown.stage == "writing" { ProgressView(value: shown.share ?? 0).tint(.leaf) }
        Keys(shown: shown)
      }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
  }
}

/// An answer that has just come, under the camera. The recording goes on: its clock stays beside the camera.
struct Answered: View {
  let answer: Shown.Answer

  var body: some View {
    // As many words as there is room for, then the largest text.
    ViewThatFits(in: .vertical) {
      parts(3).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
      parts(2).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
      parts(2).dynamicTypeSize(...DynamicTypeSize.xLarge)
      parts(2).dynamicTypeSize(...DynamicTypeSize.large)
    }
    .frame(maxHeight: 88)
    .accessibilityElement(children: .combine)
  }

  private func parts(_ lines: Int) -> some View {
    VStack(alignment: .leading, spacing: 4) {
      Text(answer.question).font(.headline).foregroundStyle(.white).lineLimit(1).minimumScaleFactor(0.85)
      Text(answer.text).font(.subheadline).foregroundStyle(.white.opacity(0.85)).lineLimit(lines).fixedSize(horizontal: false, vertical: true)
      if let said = answer.said {
        HStack(spacing: 5) {
          Image(systemName: "clock")
          Text(said).lineLimit(1)
        }
        .font(.footnote).foregroundStyle(Color.leaf)
      }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
  }
}

struct RecordingIsland: Widget {
  var body: some WidgetConfiguration {
    ActivityConfiguration(for: RecordingAttributes.self) { context in
      Whole(shown: context.state, stale: context.isStale)
        .activityBackgroundTint(Color(red: 0.06, green: 0.16, blue: 0.13).opacity(0.86))
        .activitySystemActionForegroundColor(.white)
        .widgetURL(context.state.leads)
    } dynamicIsland: { context in
      let shown = context.state
      return DynamicIsland {
        // Each side of the camera, then all the width for the title.
        DynamicIslandExpandedRegion(.leading) {
          Group {
            if shown.answer == nil {
              Image("Leaf").resizable()
            } else {
              Color.white.opacity(0.14).overlay { Image(systemName: "sparkles").font(.system(size: 17)).foregroundStyle(Color.leaf) }
            }
          }
          .frame(width: 32, height: 32)
          .clipShape(.rect(cornerRadius: 8))
          .padding(.leading, 6)
        }
        DynamicIslandExpandedRegion(.trailing) {
          Group {
            if shown.stage == "writing" { Progress(shown: shown) } else { Clock(shown: shown, stale: context.isStale, font: .system(size: 22)) }
          }
          .frame(height: 32)
          .padding(.trailing, 6)
        }
        DynamicIslandExpandedRegion(.bottom) {
          Group {
            if let answer = shown.answer { Answered(answer: answer) } else { Below(shown: shown, stale: context.isStale) }
          }
          .padding(.horizontal, 6)
        }
      } compactLeading: {
        Image(systemName: shown.symbol).foregroundStyle(shown.tint)
      } compactTrailing: {
        if shown.stage == "writing" { Progress(shown: shown) } else { Clock(shown: shown, stale: context.isStale, font: .system(size: 14, weight: .semibold)) }
      } minimal: {
        if shown.stage == "writing" { Progress(shown: shown) } else { Image(systemName: shown.symbol).foregroundStyle(shown.tint) }
      }
      .keylineTint(shown.answer == nil ? shown.tint : .leaf)
      .widgetURL(shown.leads)
    }
    .supplementalActivityFamilies([.small])
  }
}
