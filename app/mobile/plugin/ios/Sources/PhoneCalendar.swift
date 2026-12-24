// The phone's calendar (EventKit), read only: the same events, with the same identifiers, as the
// Mac's sidecar gives (audio/KhairanAudio, Calendar.swift), so that a meeting planned on one is
// known on the other.

import EventKit
import Foundation

struct CalendarAnswer: Encodable {
  /// `granted`, `denied` or `unknown` (never asked).
  let state: String
  let events: [Event]

  struct Event: Encodable {
    let id: String
    let title: String
    let start: String
    let end: String
    let all_day: Bool
    let location: String?
    let url: String?
    let notes: String?
    let calendar: String?
    let attendees: [Attendee]
    let series: String?
  }

  struct Attendee: Encodable {
    let name: String?
    let email: String?
    let status: String
    let organizer: Bool
    let me: Bool
  }
}

enum PhoneCalendar {
  private static let store = EKEventStore()

  static func read(ask: Bool, days: Int) async -> CalendarAnswer {
    if ask, state() == "unknown" { _ = try? await store.requestFullAccessToEvents() }
    let state = state()
    guard state == "granted" else { return CalendarAnswer(state: state, events: []) }
    let from = Calendar.current.startOfDay(for: .now)
    let to = Calendar.current.date(byAdding: .day, value: max(1, min(days, 31)), to: from) ?? from
    let found = store.events(matching: store.predicateForEvents(withStart: from, end: to, calendars: nil))
    let events = found.filter { !$0.isAllDay && $0.status != .canceled }.sorted { $0.startDate < $1.startDate }.prefix(200)
    return CalendarAnswer(state: state, events: events.map(event))
  }

  private static func state() -> String {
    switch EKEventStore.authorizationStatus(for: .event) {
    case .fullAccess: "granted"
    case .notDetermined: "unknown"
    default: "denied"
    }
  }

  private static func event(_ ev: EKEvent) -> CalendarAnswer.Event {
    let recurring = ev.hasRecurrenceRules || ev.isDetached
    let shared: String? = ev.calendarItemExternalIdentifier ?? ev.eventIdentifier
    let base = shared ?? UUID().uuidString
    let occurrence = Int((ev.occurrenceDate ?? ev.startDate).timeIntervalSince1970)
    return .init(
      id: recurring ? "\(base)-\(occurrence)" : base,
      title: ev.title ?? "",
      start: iso(ev.startDate),
      end: iso(ev.endDate),
      all_day: ev.isAllDay,
      location: ev.location,
      url: ev.url?.absoluteString,
      notes: ev.notes.map { String($0.prefix(4000)) },
      calendar: ev.calendar?.title,
      attendees: (ev.attendees ?? []).map { attendee($0, organizer: ev.organizer?.url) },
      series: recurring ? shared : nil
    )
  }

  private static func attendee(_ p: EKParticipant, organizer: URL?) -> CalendarAnswer.Attendee {
    let status =
      switch p.participantStatus {
      case .accepted: "accepted"
      case .declined: "declined"
      case .tentative: "tentative"
      case .pending: "pending"
      default: "unknown"
      }
    let address = p.url.absoluteString
    let email = address.lowercased().hasPrefix("mailto:") ? String(address.dropFirst(7)).removingPercentEncoding : nil
    return .init(name: p.name, email: email, status: status, organizer: organizer != nil && p.url == organizer, me: p.isCurrentUser)
  }

  private static func iso(_ date: Date) -> String {
    date.formatted(.iso8601.year().month().day().timeZone(separator: .colon).time(includingFractionalSeconds: false).timeSeparator(.colon))
  }
}
