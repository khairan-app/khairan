// What the phone chose for the wrist (`docs/contracts.md` §12), as it was last told. The Kotlin twin is `State.kt`.

import Foundation

struct Coming: Codable, Hashable, Sendable {
  var key: String
  var start: Int
  var end: Int
  var title: String
  var place: String?
  var call: String?

  /// Never recorded by the watch.
  var secret: Bool { key.hasPrefix("secret:") }
}

/// What a reminder of the phone says of its meeting.
struct Reminder: Equatable, Sendable {
  /// As the phone names it, without its kind.
  var id: String
  var at: Int
}

struct ToDo: Codable, Hashable, Sendable, Identifiable {
  var id: Int
  var text: String
  var due: String?
}

/// What the phone's own microphone records.
struct Live: Codable, Equatable, Sendable {
  /// The meeting, for what is asked about it. `nil`: it is confidential, or the phone does not say.
  var key: String?
  var title: String
  var secret: Bool
  var paused: Bool
  /// What took its microphone: `call`, `app`, `microphone`.
  var interrupted: String?
  /// Seconds recorded, for a clock that stands still.
  var recorded: Int
  /// When a recording without a pause would have started, for one that runs.
  var since: Int
  var aside: Bool
}

struct Report: Codable, Equatable, Sendable {
  var title: String
  var minutes: Int
  var project: String?
  var brief: String
  var actions: [ToDo]
}

/// The computer whose AI answers what is asked about the phone's recording.
struct Answerer: Codable, Equatable, Sendable {
  /// Its name.
  var by: String
  /// It is within reach of the phone: a question goes at once.
  var near: Bool
  /// The user was told on the phone which AI reads what is asked, and agreed. No question leaves before.
  var agreed: Bool
}

/// A question put from the wrist, and what became of it.
struct Asked: Codable, Equatable, Sendable, Identifiable {
  /// Given here.
  var id: String
  /// The meeting it is about.
  var key: String
  /// `nil` until the phone wrote it.
  var text: String?
  /// `writes`, `waits`, `runs`; then `done`, `none` or `nothing`: no answer, nothing was heard.
  var state: String
  /// The answer, or why there is none.
  var answer: String?
  /// The phone has more of it.
  var more: Bool
  /// The second of the meeting it rests on.
  var at: Int?
  /// Who spoke then.
  var who: String?

  /// Nothing more comes.
  var over: Bool { ["done", "none", "nothing"].contains(state) }
}

/// The little that the system hands over while this app is off the screen: what a watch face shows, and nothing confidential
/// (`face()` in `wrist.rs`). Not on Wear OS, where nothing is left with the system.
struct Face: Codable, Equatable, Sendable {
  struct Live: Codable, Equatable, Sendable {
    var paused: Bool
    var recorded: Int
    var since: Int
  }
  struct Next: Codable, Equatable, Sendable {
    var start: Int
    var end: Int
    var title: String
  }
  var rev: Int
  var live: Live?
  var next: Next?
}

struct State: Codable, Equatable, Sendable {
  var rev = 0
  /// Empty: the phone never said.
  var lang = ""
  /// The watch may use its own microphone.
  var mic = true
  /// « Prévenez les personnes présentes », by the phone's setting.
  var warn = true
  var live: Live?
  /// `nil`: not shown on the wrist, by the phone's setting.
  var meetings: [Coming]? = []
  var until = 0
  /// `nil`: not shown on the wrist.
  var actions: [ToDo]? = []
  var open = 0
  var report: Report?
  /// The recordings of this watch whose meeting is confidential.
  var secret: [String]? = []
  /// `nil`: nothing may be asked about what the phone records, or it does not know how.
  var ask: Answerer?
  /// The last questions put from this wrist, the last one first.
  var asked: [Asked]? = []

  /// The meeting that a question would be about.
  var askable: String? { ask == nil ? nil : live?.key }

  /// The meeting that « Enregistrer » would record: around the user, under way or in less than an hour.
  func next(_ now: Int) -> Coming? { meetings?.first { $0.call == nil && $0.end > now && $0.start - now < 3_600 } }

  /// A confidential one has another name here, and still its time: it must not be taken for a new meeting.
  func about(_ reminder: Reminder) -> Coming? {
    meetings?.first { $0.key.split(separator: ":", maxSplits: 1).last.map(String.init) == reminder.id } ?? meetings?.first { $0.secret && $0.start == reminder.at }
  }

  /// The one a watch face announces: the next of the day to come, whatever it is.
  func announced(_ now: Int) -> Coming? { meetings?.first { $0.end > now && $0.start - now < 24 * 3_600 } }
}
