// The words of the watch, the same on both systems (`words.json`), and what the clock and the calendar make of them. The Kotlin
// twin is `Words.kt`.

import Foundation

struct Words: Sendable {
  let lang: String
  private let all: [String: String]

  init(_ json: Data, _ lang: String) {
    struct Of: Decodable {
      let apple: [String: String]
      let words: [String: String]
    }
    self.lang = lang
    let of = (try? JSONDecoder().decode([String: Of].self, from: json))?[lang]
    all = of?.words.mapValues { text in of?.apple.reduce(text) { $0.replacingOccurrences(of: "{\($1.key)}", with: $1.value) } ?? text } ?? [:]
  }

  /// The phone's language, or the watch's until it said one.
  static func choose(_ said: String, _ system: String) -> String {
    let lang = said.isEmpty ? String(system.prefix(2)).lowercased() : said
    return ["fr", "en"].contains(lang) ? lang : "en"
  }

  var keys: Set<String> { Set(all.keys) }

  subscript(_ key: String) -> String { all[key] ?? key }

  /// Why the sound stopped. One that this version does not know is still said.
  func cut(_ why: String) -> String { self[["cut_\(why)", "\(why)_stop"].first { all[$0] != nil } ?? "cut_microphone"] }

  func say(_ key: String, _ with: KeyValuePairs<String, Any>) -> String {
    with.reduce(self[key]) { $0.replacingOccurrences(of: "{\($1.key)}", with: "\($1.value)") }
  }

  private func two(_ n: Int) -> String { n < 10 ? "0\(n)" : "\(n)" }

  /// Of a recording: « 24:18 », « 1:02:03 ».
  func clock(_ seconds: Double) -> String {
    let s = Int(seconds)
    return s < 3_600 ? "\(s / 60):\(two(s % 60))" : "\(s / 3_600):\(two(s / 60 % 60)):\(two(s % 60))"
  }

  /// The same for a screen reader, which takes « 24:18 » for a time of the day: « 24 min 18 s », « 1 h 02 ».
  func spoken(_ seconds: Double) -> String {
    let s = Int(seconds)
    if s >= 3_600 { return say("hours", ["h": s / 3_600, "m": two(s / 60 % 60)]) }
    return [s < 60 ? nil : say("minutes", ["n": s / 60]), s >= 60 && s % 60 == 0 ? nil : "\(s % 60) s"].compactMap(\.self).joined(separator: " ")
  }

  /// « 42 min », « 1 h 05 »: at least a minute.
  func long(_ seconds: Double) -> String {
    let minutes = max(1, Int((seconds / 60).rounded()))
    return minutes < 60 ? say("minutes", ["n": minutes]) : say("hours", ["h": minutes / 60, "m": two(minutes % 60)])
  }

  /// « dans 6 min », « 16:00 »; one that has begun shows its hour: « En cours » is said of a recording. Only what comes within the hour is counted in minutes.
  func at(_ meeting: Coming, _ now: Int, _ zone: TimeZone, short: Bool = false) -> String {
    let left = (meeting.start - now + 59) / 60
    return (1...60).contains(left) ? say(short ? "in_short" : "in", ["n": left]) : hour(meeting.start, zone)
  }

  func hour(_ at: Int, _ zone: TimeZone) -> String { of("HH:mm", Date(timeIntervalSince1970: Double(at)), zone) }

  /// « 14:30, Salle Pléiade ».
  func place(_ meeting: Coming, _ zone: TimeZone) -> String { [hour(meeting.start, zone), meeting.place].compactMap(\.self).joined(separator: ", ") }

  private func of(_ format: String, _ date: Date, _ zone: TimeZone) -> String {
    let made = DateFormatter()
    made.locale = Locale(identifier: lang == "fr" ? "fr_FR" : "en_GB")
    made.timeZone = zone
    made.dateFormat = format
    return made.string(from: date)
  }

  /// The due day of an action, in words, and whether it is late. `today`: like the due day, without a zone.
  func due(_ due: String?, today: String) -> (text: String, late: Bool)? {
    guard let due else { return nil }
    guard let utc = TimeZone(secondsFromGMT: 0), let day = Words.day(due), let now = Words.day(today) else { return (due, false) }
    let away = Int((day.timeIntervalSince(now) / 86_400).rounded())
    let said = of((-6...6).contains(away) ? "EEEE" : lang == "fr" ? "d MMM" : "MMM d", day, utc)
    // French says « 1er janv. », and the system « 1 janv. ».
    let near = said.hasPrefix("1 ") ? "1er" + said.dropFirst() : said
    switch away {
    case -1: return (say("late", ["day": self["yesterday"]]), true)
    case ..<0: return (say("late", ["day": near]), true)
    case 0: return (self["today"], false)
    case 1: return (self["tomorrow"], false)
    default: return (near.prefix(1).uppercased() + near.dropFirst(), false)
    }
  }

  private static func day(_ text: String) -> Date? { try? Date(text, strategy: .iso8601.year().month().day()) }

  /// The day it is where the watch is.
  static func today() -> String { Date().formatted(Date.ISO8601FormatStyle(timeZone: .current).year().month().day()) }

  /// What waits here for the phone; `nil`: nothing.
  func waiting(_ waiting: Waiting) -> String? {
    if waiting.full && waiting.any { return self["phone_full"] }
    if waiting.seconds > 0 { return say("to_send", ["time": long(waiting.seconds)]) }
    let (count, what) = waiting.notes > 0 ? (waiting.notes, "note") : (waiting.questions, "question")
    if count == 1 { return self["to_send_\(what)"] }
    return count > 1 ? say("to_send_\(what)s", ["n": count]) : nil
  }
}
