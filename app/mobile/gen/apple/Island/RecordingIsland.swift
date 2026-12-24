// The recording on the Dynamic Island, the lock screen and the Smart Stack of a watch. It draws what the app gives it.

import ActivityKit
import AppIntents
import SwiftUI
import WidgetKit

typealias Shown = RecordingAttributes.ContentState

@main
struct Island: WidgetBundle {
  var body: some Widget { RecordingIsland() }
}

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

  var clock: String {
    let s = Int(recorded)
    let end = String(format: "%02d:%02d", s % 3600 / 60, s % 60)
    return s < 3600 ? end : "\(s / 3600):\(end)"
  }
}

struct Clock: View {
  let shown: Shown
  let stale: Bool
  let size: CGFloat
  var weight = Font.Weight.regular
  /// A clock that runs by itself takes all the width there is, unless it is told.
  private var width: CGFloat { size * (shown.recorded < 3300 ? 2.9 : 4.1) }

  var body: some View {
    Group {
      // A clock that runs by itself says nothing true once the app is gone.
      if shown.stage == "recording", !stale {
        Text(timerInterval: shown.since...shown.since.addingTimeInterval(24 * 3600), countsDown: false)
      } else {
        Text(shown.clock)
      }
    }
    .font(.system(size: size, weight: weight))
    .monospacedDigit()
    .foregroundStyle(stale ? Color.wait : shown.tint)
    .multilineTextAlignment(.trailing)
    .lineLimit(1)
    .minimumScaleFactor(0.7)
    .frame(width: width, alignment: .trailing)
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
      Text(shown.title).font(.system(size: 17, weight: .semibold)).foregroundStyle(.white).lineLimit(1)
      HStack(spacing: 6) {
        if shown.stage == "recording", !stale { Circle().fill(Color.live).frame(width: 7, height: 7) }
        Text(stale ? shown.gone : shown.line).font(.system(size: 14)).foregroundStyle(.white.opacity(0.75)).lineLimit(stale ? 2 : 1)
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
        Clock(shown: shown, stale: stale, size: 17, weight: .semibold)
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

  private var large: some View {
    VStack(spacing: 13) {
      HStack(spacing: 12) {
        Image("Leaf").resizable().frame(width: 44, height: 44).clipShape(.rect(cornerRadius: 11))
        Name(shown: shown, stale: stale)
        Spacer(minLength: 6)
        if shown.stage == "writing" { Progress(shown: shown) } else { Clock(shown: shown, stale: stale, size: 29) }
      }
      if !stale {
        if shown.stage == "recording" { Bars(bars: shown.bars) }
        if shown.stage == "writing" { ProgressView(value: shown.share ?? 0).tint(.leaf) }
        Keys(shown: shown)
      }
    }
    .padding(16)
  }
}

struct RecordingIsland: Widget {
  var body: some WidgetConfiguration {
    ActivityConfiguration(for: RecordingAttributes.self) { context in
      Whole(shown: context.state, stale: context.isStale)
        .activityBackgroundTint(Color(red: 0.06, green: 0.16, blue: 0.13).opacity(0.86))
        .activitySystemActionForegroundColor(.white)
    } dynamicIsland: { context in
      let shown = context.state
      return DynamicIsland {
        DynamicIslandExpandedRegion(.leading) {
          Image("Leaf").resizable().frame(width: 42, height: 42).clipShape(.rect(cornerRadius: 10)).padding(.leading, 4)
        }
        DynamicIslandExpandedRegion(.center) {
          Name(shown: shown, stale: context.isStale).frame(maxWidth: .infinity, alignment: .leading)
        }
        DynamicIslandExpandedRegion(.trailing, priority: 1) {
          Group {
            if shown.stage == "writing" { Progress(shown: shown) } else { Clock(shown: shown, stale: context.isStale, size: 22) }
          }
          .padding(.trailing, 4)
        }
        DynamicIslandExpandedRegion(.bottom) {
          if !context.isStale {
            // iOS cuts what goes beyond 160 points, the camera's line among them.
            VStack(spacing: 8) {
              if shown.stage == "recording" { Bars(bars: shown.bars, height: 18) }
              if shown.stage == "writing" { ProgressView(value: shown.share ?? 0).tint(.leaf) }
              Keys(shown: shown)
            }
          }
        }
      } compactLeading: {
        Image(systemName: shown.symbol).foregroundStyle(shown.tint)
      } compactTrailing: {
        if shown.stage == "writing" { Progress(shown: shown) } else { Clock(shown: shown, stale: context.isStale, size: 14, weight: .semibold) }
      } minimal: {
        if shown.stage == "writing" { Progress(shown: shown) } else { Image(systemName: shown.symbol).foregroundStyle(shown.tint) }
      }
      .keylineTint(shown.tint)
    }
    .supplementalActivityFamilies([.small])
  }
}
