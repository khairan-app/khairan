// What the widgets of the watch draw: 72 and 73 of the mockups. Here and not beside the widgets, to be drawn on a Mac too.

import SwiftUI
import WidgetKit

/// The next meeting, or the recording under way.
struct NextFace: View {
  let shown: OnFace
  let moment: Moment
  let words: Words

  var body: some View {
    HStack(spacing: 7) {
      Capsule().fill(shown.recording == nil ? Color.green : .live).frame(width: 3).widgetAccentable()
      // On the face of a small watch there is room for two lines.
      ViewThatFits(in: .vertical) {
        lines(true)
        lines(false)
      }
      Spacer(minLength: 0)
    }
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    // There is only this much room, whatever the size of the words.
    .minimumScaleFactor(0.85).dynamicTypeSize(...DynamicTypeSize.xxLarge)
  }

  @ViewBuilder private func lines(_ all: Bool) -> some View {
    VStack(alignment: .leading, spacing: 0) {
      if let recording = shown.recording {
        Line(words[recording.paused ? "paused" : "recording"], 13, .medium, recording.paused ? .amber : .liveWords, lines: 1).widgetAccentable()
        Line(recording.title.isEmpty ? words["meeting"] : recording.title, 15, .semibold, lines: 1).privacySensitive()
        if all { Clock(recording: recording, words: words) }
      } else if let meeting = moment.meeting {
        Line(words.at(meeting, moment.from, .current, short: true), 13, .medium, .green, lines: 1).widgetAccentable()
        Line(meeting.title, 15, .semibold, lines: 1).privacySensitive()
        if all, let place = meeting.place { Line(place, 13, .regular, .soft, lines: 1).privacySensitive() }
      } else {
        Line("Khairan", 13, .medium, .green, lines: 1).widgetAccentable()
        Line(words[shown.lang.isEmpty ? "never" : "nothing_planned"], 13, .regular, .soft, lines: shown.lang.isEmpty ? 3 : 1)
      }
    }
  }
}

/// It runs by itself on the watch face.
private struct Clock: View {
  let recording: OnFace.Recording
  let words: Words

  var body: some View {
    Group {
      if recording.paused {
        Text(words.clock(Double(recording.recorded))).accessibilityLabel(words.spoken(Double(recording.recorded)))
      } else {
        Text(Date(timeIntervalSince1970: Double(recording.since)), style: .timer)
      }
    }
    .sized(13).monospacedDigit().foregroundStyle(Color.soft).lineLimit(1)
  }
}

/// On one line, above the time.
struct NextLine: View {
  let shown: OnFace
  let moment: Moment
  let words: Words

  var body: some View {
    if let recording = shown.recording {
      Text(words[recording.paused ? "paused" : "recording"])
    } else if let meeting = moment.meeting {
      Text(words.at(meeting, moment.from, .current, short: true) + " " + meeting.title).privacySensitive()
    } else {
      Text(words["nothing_planned"])
    }
  }
}

/// The first thing to do.
struct ToDoFace: View {
  let shown: OnFace
  let words: Words

  var body: some View {
    let first = shown.actions?.first
    HStack(spacing: 7) {
      Capsule().fill(Color.green).frame(width: 3).widgetAccentable()
      ViewThatFits(in: .vertical) {
        lines(first, 2, due: true)
        lines(first, 2, due: false)
        lines(first, 1, due: false)
      }
      Spacer(minLength: 0)
    }
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    // There is only this much room, whatever the size of the words.
    .minimumScaleFactor(0.85).dynamicTypeSize(...DynamicTypeSize.xxLarge)
  }

  private func lines(_ first: ToDo?, _ most: Int, due: Bool) -> some View {
    VStack(alignment: .leading, spacing: 0) {
      Line(shown.open > 0 ? words.say("to_do_many", ["n": shown.open]) : words["to_do"], 13, .medium, .green, lines: 1).widgetAccentable()
      if let first {
        Line(first.text, 14, .medium, lines: most).privacySensitive()
        if due, let day = words.due(first.due, today: Words.today()) { Line(day.text, 13, .regular, day.late ? .liveWords : .soft, lines: 1) }
      } else {
        Line(words[shown.lang.isEmpty ? "never" : shown.actions == nil ? "off" : "nothing"], 13, .regular, .soft, lines: 2)
      }
    }
  }
}

/// A round one: it opens a page, and says so with one sign.
struct RoundFace: View {
  let icon: String
  var number: Int?
  /// What is touched the most, in the green of the app.
  var first = false

  var body: some View {
    ZStack {
      if first { Circle().fill(.main) } else { Circle().fill(Color.raised) }
      if let number {
        VStack(spacing: 0) {
          Image(systemName: icon).font(.system(size: 12, weight: .semibold)).foregroundStyle(Color.green).widgetAccentable()
          Text("\(number)").font(.system(size: 17, weight: .medium)).minimumScaleFactor(0.7)
        }
      } else {
        Image(systemName: icon).font(.system(size: 19, weight: .medium)).foregroundStyle(first ? .white : Color.green).widgetAccentable()
      }
    }
    .foregroundStyle(Color.words)
  }
}
