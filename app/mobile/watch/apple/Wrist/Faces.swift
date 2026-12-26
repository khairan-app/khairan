// What a watch face and the stack show, one after the other: the system draws it with the app stopped. Never anything of a confidential
// meeting, not even that there is one: a watch face is seen by everybody. The Kotlin twin is `Faces.kt`.

import Foundation

/// Between `from` and `to`, in seconds, `meeting` is the one to show; `nil`: none.
struct Moment: Equatable, Sendable {
  var from: Int
  /// `nil`: until something changes.
  var to: Int?
  var meeting: Coming?
}

/// All that the widgets of the watch read: one small file, written by the app, without anything confidential.
struct OnFace: Codable, Equatable, Sendable {
  struct Recording: Codable, Equatable, Sendable {
    var title: String
    var paused: Bool
    /// Seconds recorded, for a clock that stands still.
    var recorded: Int
    /// When a recording without a pause would have started, for one that runs.
    var since: Int
  }
  /// Empty: the phone never said.
  var lang = ""
  var mic = true
  /// `nil`: not shown on the wrist, by the phone's setting.
  var meetings: [Coming]? = []
  /// `nil`: not shown on the wrist.
  var actions: [ToDo]? = []
  var open = 0
  var recording: Recording?

  private static let most = 100

  /// All that is to come, a minute at a time only in the hour before a meeting. A meeting is announced from a day before it.
  func moments(_ now: Int) -> [Moment] {
    var state = State()
    state.meetings = meetings?.filter { !$0.secret }
    var (moments, at) = ([Moment](), now)
    while moments.count < OnFace.most {
      guard let meeting = state.announced(at) else {
        // The first second the next one is announced at (`State.announced`).
        let from = state.meetings?.filter { $0.end > at }.map { $0.start - 24 * 3_600 + 1 }.min()
        moments.append(Moment(from: at, to: from, meeting: nil))
        guard let from else { break }
        at = from
        continue
      }
      let left = meeting.start - at
      let to = left <= 0 ? meeting.end : left > 3_600 ? meeting.start - 3_600 : meeting.start - (left - 1) / 60 * 60
      moments.append(Moment(from: at, to: to, meeting: meeting))
      at = to
    }
    return moments
  }

  /// The same as `old` when only a clock that runs has moved by a breath: nothing is drawn again for that.
  func since(_ old: OnFace?) -> OnFace {
    guard var mine = recording, !mine.paused, let before = old?.recording, !before.paused, abs(before.since - mine.since) < 3 else { return self }
    (mine.since, mine.recorded) = (before.since, before.recorded)
    var same = self
    same.recording = mine
    return same
  }
}

extension Wrist {
  /// What the widgets may show now.
  var onFace: OnFace {
    let state = state
    var shown = OnFace(lang: state.lang, mic: state.mic, meetings: state.meetings?.filter { !$0.secret }, actions: state.actions, open: state.open)
    if case .some(let handed) = handedNext {
      // Without its place, unless the phone had said it before.
      shown.meetings = handed.map { next in
        [state.meetings?.first { $0.start == next.start && $0.title == next.title } ?? Coming(key: "", start: next.start, end: next.end, title: next.title)]
      } ?? []
    }
    if let run, !run.secret {
      let recorded = Int(seconds)
      shown.recording = OnFace.Recording(title: run.title, paused: run.paused != nil, recorded: recorded, since: Int(Date().timeIntervalSince1970) - recorded)
    }
    return shown
  }
}
