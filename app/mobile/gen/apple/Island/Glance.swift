// What the widgets read of the app: one small file, chosen and written in Rust (`app/mobile/src/widgets.rs`), and what was
// ticked on a widget since. Nothing here draws. The same rules are in `Glance.kt` of the Android plugin; the same cases
// check both (`app/mobile/widget-cases.json`).

import Foundation

struct Glance: Decodable, Equatable {
  struct Live: Decodable, Equatable {
    let title: String
    let paused: Bool
    let recorded: Int
    let since: Date
    let until: Date
  }

  struct Meeting: Decodable, Equatable {
    let key: String
    let start: Date
    let end: Date
    let title: String
    let place: String?
    let call: String?
  }

  struct Action: Decodable, Equatable {
    let id: Int
    let text: String
    let due: String?
    /// When it was ticked, for the app that took it in.
    let done: Date?
  }

  let version: Int
  let lang: String
  let theme: String
  let live: Live?
  let meetings: [Meeting]
  let until: Date
  let calendar: String
  let actions: [Action]
  let open: Int
  let due: [String: Int]
  let words: [String: String]
  let ticked_stays: Double

  static func read(_ data: Data) -> Glance? {
    let from = JSONDecoder()
    from.dateDecodingStrategy = .secondsSince1970
    guard let glance = try? from.decode(Glance.self, from: data), glance.version == 1 else { return nil }
    return glance
  }

  func word(_ key: String, _ fill: [String: String] = [:]) -> String {
    fill.reduce(words[key] ?? "") { $0.replacingOccurrences(of: "{\($1.key)}", with: $1.value) }
  }
}

/// Ticked on a widget, and not taken in by the app yet.
struct Tick: Equatable {
  let done: Bool
  let at: Date

  /// « done 1795699800 » or « open 1795699800 ».
  init?(_ text: String) {
    let parts = text.split(separator: " ")
    guard parts.count == 2, ["done", "open"].contains(parts[0]), let at = Double(parts[1].trimmingCharacters(in: .whitespacesAndNewlines)) else { return nil }
    done = parts[0] == "done"
    self.at = Date(timeIntervalSince1970: at)
  }

  init(done: Bool, at: Date) {
    self.done = done
    self.at = at
  }

  var text: String { "\(done ? "done" : "open") \(Int(at.timeIntervalSince1970))" }
}

/// The place of a day next to today.
enum Day: Equatable {
  case today, tomorrow, yesterday
  /// In the six days before or after: its name is enough.
  case near(Date)
  case far(Date)
}

/// « 12 févr. », as the phone writes it in `locale`. French says « 1er févr. », as the app does, and the phone « 1 févr. ».
func dayAndMonth(_ date: Date, _ locale: Locale) -> String {
  let words = date.formatted(Date.FormatStyle(locale: locale).day().month(.abbreviated))
  return locale.language.languageCode == .french ? words.replacing(/^1(?=\s)/, with: "1er") : words
}

/// The file as it is to be drawn at some moment.
struct Seen {
  let glance: Glance
  var ticks: [Int: Tick] = [:]
  let now: Date
  var calendar = Calendar(identifier: .gregorian)

  // MARK: Meetings

  /// A meeting that has begun leaves its place to the next one after ten minutes.
  static let begun = 600.0
  /// From when a meeting is « in 25 minutes », and no longer « today ».
  static let soon = 3600.0

  enum Top: Equatable {
    case live(Glance.Live)
    /// It was recording, and the app says nothing any more.
    case gone(Glance.Live)
    case meeting(Glance.Meeting)
    case none
    /// The calendar is not read: there may be meetings.
    case closed
    /// The app was not opened for so long that nothing is known.
    case later
  }

  var top: Top {
    if let live = glance.live { return now < live.until ? .live(live) : .gone(live) }
    if let next { return .meeting(next) }
    if now >= glance.until { return .later }
    return glance.calendar == "granted" ? .none : .closed
  }

  var next: Glance.Meeting? { glance.meetings.first { $0.start.addingTimeInterval(Self.begun) > now && $0.end > now } }

  enum When: Equatable {
    case now, soon
    case day(Day)
  }

  func when(_ meeting: Glance.Meeting) -> When {
    if meeting.start <= now { return .now }
    if meeting.start.timeIntervalSince(now) <= Self.soon { return .soon }
    return .day(day(meeting.start))
  }

  func day(_ date: Date) -> Day {
    let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: now), to: calendar.startOfDay(for: date)).day ?? 0
    return switch days {
    case 0: .today
    case 1: .tomorrow
    case -1: .yesterday
    case -6...6: .near(date)
    default: .far(date)
    }
  }

  // MARK: Actions

  struct Line: Equatable {
    let action: Glance.Action
    let done: Bool
  }

  /// Ticked, a line stays a while where it was.
  var lines: [Line] {
    glance.actions.compactMap { action in
      let tick = ticks[action.id]
      let done = tick.map { $0.done ? $0.at : nil } ?? action.done
      if let done, now >= done.addingTimeInterval(glance.ticked_stays) { return nil }
      return Line(action: action, done: done != nil)
    }
  }

  /// What was ticked since the app counted.
  private func since(_ which: (Glance.Action) -> Bool) -> Int {
    glance.actions.filter(which).reduce(0) { sum, action in
      guard let tick = ticks[action.id], tick.done != (action.done != nil) else { return sum }
      return sum + (tick.done ? -1 : 1)
    }
  }

  var open: Int { max(0, glance.open + since { _ in true }) }

  var late: Int {
    let today = iso(now)
    return max(0, glance.due.filter { $0.key < today }.values.reduce(0, +) + since { date($0.due) != nil && ($0.due ?? "") < today })
  }

  func isLate(_ action: Glance.Action) -> Bool { date(action.due).map { $0 < calendar.startOfDay(for: now) } ?? false }

  private func iso(_ day: Date) -> String {
    let d = calendar.dateComponents([.year, .month, .day], from: day)
    return String(format: "%04d-%02d-%02d", d.year ?? 0, d.month ?? 0, d.day ?? 0)
  }

  /// `nil`: words, as they were said in the meeting.
  func date(_ due: String?) -> Date? {
    let parts = (due ?? "").split(separator: "-", omittingEmptySubsequences: false)
    guard parts.count == 3, parts.map(\.count) == [4, 2, 2], let y = Int(parts[0]), let m = Int(parts[1]), let d = Int(parts[2]) else { return nil }
    return calendar.date(from: DateComponents(year: y, month: m, day: d))
  }

  // MARK: Time

  /// When something drawn is no longer true, up to where the file knows.
  var changes: [Date] {
    var all: [Date] = [glance.until]
    for m in glance.meetings {
      all += [m.start.addingTimeInterval(-Self.soon), m.start, m.start.addingTimeInterval(Self.begun), m.end]
    }
    var midnight = calendar.startOfDay(for: now)
    while let next = calendar.date(byAdding: .day, value: 1, to: midnight), next <= glance.until {
      all.append(next)
      midnight = next
    }
    if let live = glance.live { all.append(live.until) }
    for action in glance.actions {
      if let done = ticks[action.id].map({ $0.done ? $0.at : nil }) ?? action.done { all.append(done.addingTimeInterval(glance.ticked_stays)) }
    }
    return Array(Set(all.filter { $0 > now })).sorted()
  }

  func at(_ moment: Date) -> Seen { Seen(glance: glance, ticks: ticks, now: moment, calendar: calendar) }
}
