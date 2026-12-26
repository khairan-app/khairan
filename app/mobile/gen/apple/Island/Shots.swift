// When the widgets are drawn, and with what: the file of the app as it stands, then each moment when something it says changes.

import SwiftUI
import WidgetKit

struct Shot: TimelineEntry {
  enum What {
    case seen(Seen)
    /// The app was never opened, or not since it was updated.
    case never
    /// The phone was not unlocked since it started: the file cannot be read yet.
    case closed
  }

  let date: Date
  let what: What

  var seen: Seen? { if case .seen(let seen) = what { seen } else { nil } }
}

struct Shots: TimelineProvider {
  /// The system draws them all in advance: a day or two of a busy week.
  private static let most = 40

  func placeholder(in context: Context) -> Shot { Shot(date: .now, what: .seen(.example)) }

  func getSnapshot(in context: Context, completion: @escaping (Shot) -> Void) {
    completion(context.isPreview ? placeholder(in: context) : Shot(date: .now, what: Self.read()))
  }

  func getTimeline(in context: Context, completion: @escaping (Timeline<Shot>) -> Void) {
    switch Self.read() {
    case .seen(let seen):
      let changes = seen.changes.prefix(Self.most)
      completion(Timeline(entries: ([seen.now] + changes).map { Shot(date: $0, what: .seen(seen.at($0))) }, policy: .atEnd))
    case .never: completion(Timeline(entries: [Shot(date: .now, what: .never)], policy: .never))
    case .closed: completion(Timeline(entries: [Shot(date: .now, what: .closed)], policy: .after(.now.addingTimeInterval(120))))
    }
  }

  static func read() -> Shot.What {
    guard let folder = WidgetFolder.url else { return .never }
    let file = folder.appending(path: "glance.json")
    guard let data = try? Data(contentsOf: file) else { return FileManager.default.fileExists(atPath: file.path) ? .closed : .never }
    guard let glance = Glance.read(data) else { return .never }
    return .seen(Seen(glance: glance, ticks: ticks(), now: .now, calendar: .here))
  }

  /// The app renames one while it takes it in. Ticked again meanwhile, the last one counts.
  private static func ticks() -> [Int: Tick] {
    guard let folder = WidgetFolder.ticks, let files = try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) else { return [:] }
    var all: [Int: Tick] = [:]
    for file in files.sorted(by: { ($0.pathExtension == "taken" ? 0 : 1) < ($1.pathExtension == "taken" ? 0 : 1) }) where ["", "taken"].contains(file.pathExtension) {
      guard let id = Int(file.deletingPathExtension().lastPathComponent), let text = try? String(contentsOf: file, encoding: .utf8) else { continue }
      if let tick = Tick(text) { all[id] = tick }
    }
    return all
  }
}

extension Calendar {
  /// The days are Gregorian in the file, whatever the calendar of the phone.
  static var here: Calendar {
    var here = Calendar(identifier: .gregorian)
    here.timeZone = .autoupdatingCurrent
    return here
  }
}

extension Seen {
  /// What the gallery shows: nobody's.
  static var example: Seen {
    let fr = Locale.current.language.languageCode == .french
    func say(_ inFrench: String, _ inEnglish: String) -> String { fr ? inFrench : inEnglish }
    let now = Date.now
    func day(_ days: Int) -> String {
      let d = Calendar.current.dateComponents([.year, .month, .day], from: now.addingTimeInterval(Double(days) * 86400))
      return String(format: "%04d-%02d-%02d", d.year ?? 0, d.month ?? 0, d.day ?? 0)
    }
    let start = Date(timeIntervalSince1970: ((now.timeIntervalSince1970 + 22 * 60) / 300).rounded(.up) * 300)
    let glance = Glance(
      version: 1, lang: fr ? "fr" : "en", theme: "system", live: nil,
      meetings: [
        .init(
          key: "", start: start, end: start.addingTimeInterval(3600), title: say("Atelier Brindille", "Brindille workshop"), place: say("Salle Pléiade", "Pleiades room"),
          call: nil)
      ],
      until: now.addingTimeInterval(7 * 86400), calendar: "granted",
      actions: [
        .init(id: 1, text: say("Envoyer les photos de la visite", "Send the photos of the visit"), due: day(0), done: nil),
        .init(id: 2, text: say("Prévenir le support de la date", "Tell the support team the date"), due: day(1), done: now),
        .init(id: 3, text: say("Ajouter la reprise en cas d’erreur", "Add a retry after an error"), due: day(2), done: nil),
      ],
      open: 3, due: [:],
      words: [
        "in": say("Dans {time}", "In {time}"), "today": say("Aujourd’hui", "Today"), "tomorrow": say("Demain", "Tomorrow"),
        "record_this": say("Enregistrer « {title} »", "Record “{title}”"), "to_do": say("À faire", "To do"), "open_many": say("{n} ouvertes", "{n} open"),
        "new_note": say("Nouvelle note", "New note"), "write": say("Écrire quelque chose", "Write something"),
      ],
      ticked_stays: 300)
    return Seen(glance: glance, now: now, calendar: .here)
  }
}
