import Foundation
import Testing

@testable import Glance

/// The same cases as `GlanceTest.kt` of the Android plugin.
private struct Case: Decodable, CustomTestStringConvertible {
  struct Expected: Decodable {
    let top: String
    let when: String?
    let open: Int?
    let late: Int?
    let lines: [String]?
    let days: [String]?
    let changes: [Double]?
  }

  let name: String
  let now: Double
  let zone: String
  let ticks: [String: String]
  let expected: Expected
  var testDescription: String { name }

  static let file = URL(filePath: #filePath).appending(path: "../../../../widget-cases.json").standardized
  static let all: [(Case, Data)] = {
    guard let data = try? Data(contentsOf: file), let cases = try? JSONDecoder().decode([Case].self, from: data),
      let raw = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]]
    else { return [] }
    return zip(cases, raw).map { ($0, (try? JSONSerialization.data(withJSONObject: $1["glance"] ?? [:])) ?? Data()) }
  }()
}

@Test func thereAreCases() { #expect(Case.all.count > 15) }

@Test(arguments: Case.all.indices) func drawsWhatIsTrue(at i: Int) throws {
  let (one, data) = Case.all[i]
  let says = Comment(rawValue: one.name)
  guard let glance = Glance.read(data) else {
    #expect(one.expected.top == "never", says)
    return
  }
  var calendar = Calendar(identifier: .gregorian)
  calendar.timeZone = try #require(TimeZone(identifier: one.zone))
  let ticks = Dictionary(uniqueKeysWithValues: one.ticks.compactMap { id, text in Tick(text).map { (Int(id) ?? 0, $0) } })
  let seen = Seen(glance: glance, ticks: ticks, now: Date(timeIntervalSince1970: one.now), calendar: calendar)

  func day(_ day: Day) -> String {
    func iso(_ d: Date) -> String { d.formatted(Date.ISO8601FormatStyle(timeZone: calendar.timeZone).year().month().day()) }
    return switch day {
    case .today: "today"
    case .tomorrow: "tomorrow"
    case .yesterday: "yesterday"
    case .near(let d): "near \(iso(d))"
    case .far(let d): "far \(iso(d))"
    }
  }

  var when: String?
  let top =
    switch seen.top {
    case .live: "live"
    case .gone: "gone"
    case .none: "none"
    case .closed: "closed"
    case .later: "later"
    case .meeting(let m): m.key
    }
  if case .meeting(let m) = seen.top {
    when =
      switch seen.when(m) {
      case .now: "now"
      case .soon: "soon"
      case .day(let d): day(d)
      }
  }
  #expect(top == one.expected.top, says)
  #expect(when == one.expected.when, says)
  if let open = one.expected.open { #expect(seen.open == open, says) }
  if let late = one.expected.late { #expect(seen.late == late, says) }
  if let lines = one.expected.lines { #expect(seen.lines.map { "\($0.action.id) \($0.done ? "done" : "open")" } == lines, says) }
  if let days = one.expected.days {
    let shown = glance.actions.map { a in
      (seen.date(a.due).map { day(seen.day($0)) } ?? (a.due == nil ? "" : "words")) + (seen.isLate(a) ? " late" : "")
    }
    #expect(shown == days, says)
  }
  if let changes = one.expected.changes { #expect(seen.changes.map(\.timeIntervalSince1970) == changes, says) }
}

@Test func aTickIsWrittenAsTheAppReadsIt() {
  let tick = Tick(done: true, at: Date(timeIntervalSince1970: 1_795_699_800))
  #expect(tick.text == "done 1795699800")
  #expect(Tick(tick.text) == tick)
}

/// The language is the app's, the country the phone's: French says « 1er », for the first only, whatever the country.
@Test func theFirstOfAMonthIsWrittenAsPeopleDo() throws {
  func said(_ locale: String) throws -> [String] {
    try [1, 2, 11, 21].map { day in
      let date = try #require(Calendar(identifier: .gregorian).date(from: DateComponents(year: 2027, month: 1, day: day, hour: 12)))
      return dayAndMonth(date, Locale(identifier: locale))
    }
  }
  for country in ["FR", "BE", "CA", "CH", "GB", "US"] {
    #expect(try said("fr_\(country)") == ["1er janv.", "2 janv.", "11 janv.", "21 janv."], "\(country)")
  }
  #expect(try said("en_US") == ["Jan 1", "Jan 2", "Jan 11", "Jan 21"])
  #expect(try said("en_GB") == ["1 Jan", "2 Jan", "11 Jan", "21 Jan"])
}
