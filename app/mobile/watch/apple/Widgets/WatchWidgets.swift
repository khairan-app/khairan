// What a watch face and the stack show. Touched, each opens a page of the app: nothing records from there.

import SwiftUI
import WidgetKit

@main struct WatchWidgets: WidgetBundle {
  var body: some Widget {
    NextWidget()
    ToDoWidget()
    RecordWidget()
    NoteWidget()
  }
}

/// In the language of the phone once it said one.
private func words(_ shown: OnFace = OnFace()) -> Words {
  let json = Bundle.main.url(forResource: "words", withExtension: "json").flatMap { try? Data(contentsOf: $0) } ?? Data()
  return Words(json, Words.choose(shown.lang, Locale.preferredLanguages.first ?? "en"))
}

private struct Shot: TimelineEntry {
  let date: Date
  let shown: OnFace
  let moment: Moment
  let words: Words

  /// The stack brings it up in the hour before a meeting, and while something is recorded.
  var relevance: TimelineEntryRelevance? {
    if shown.recording != nil { return TimelineEntryRelevance(score: 100) }
    guard let meeting = moment.meeting else { return TimelineEntryRelevance(score: 0) }
    return TimelineEntryRelevance(score: meeting.start - moment.from <= 3_600 ? 50 : 1)
  }
}

private struct Shots: TimelineProvider {
  func placeholder(in context: Context) -> Shot { made() }

  func getSnapshot(in context: Context, completion: @escaping (Shot) -> Void) { completion(context.isPreview ? made() : all()[0]) }

  func getTimeline(in context: Context, completion: @escaping (Timeline<Shot>) -> Void) {
    let shots = all()
    // Asked again after the last one. With a single one, nothing more is known: only the app can bring something new.
    completion(Timeline(entries: shots, policy: shots.count > 1 ? .atEnd : .never))
  }

  private func all() -> [Shot] {
    let shown = FaceFile.read()
    let words = words(shown)
    let shots = shown.moments(Int(Date().timeIntervalSince1970)).map { Shot(date: Date(timeIntervalSince1970: Double($0.from)), shown: shown, moment: $0, words: words) }
    // What is recorded does not change with the calendar.
    return shown.recording == nil ? shots : Array(shots.prefix(1))
  }

  /// For the gallery: nothing of the user's.
  private func made() -> Shot {
    let words = words()
    let from = Int(Date().timeIntervalSince1970)
    let meeting = Coming(key: "", start: from + 360, end: from + 3_960, title: words["sample"], place: words["sample_place"])
    let shown = OnFace(lang: words.lang, meetings: [meeting], actions: [ToDo(id: 1, text: words["sample_action"])], open: 3)
    return Shot(date: .now, shown: shown, moment: Moment(from: from, to: nil, meeting: meeting), words: words)
  }
}

/// A page of the app (`Model.opened`).
private func page(_ name: String) -> URL? { URL(string: "khairan-watch://\(name)") }

private struct NextWidget: Widget {
  private struct Drawn: View {
    @Environment(\.widgetFamily) private var family
    let shot: Shot
    var body: some View {
      Group {
        if family == .accessoryInline {
          NextLine(shown: shot.shown, moment: shot.moment, words: shot.words)
        } else {
          NextFace(shown: shot.shown, moment: shot.moment, words: shot.words)
        }
      }
      .containerBackground(Color.card, for: .widget)
      .widgetURL(page("record"))
    }
  }

  var body: some WidgetConfiguration {
    let words = words()
    return StaticConfiguration(kind: "next", provider: Shots()) { Drawn(shot: $0) }
      .configurationDisplayName(Text(verbatim: words["next_name"])).description(Text(verbatim: words["next_about"]))
      .supportedFamilies([.accessoryRectangular, .accessoryInline])
  }
}

private struct ToDoWidget: Widget {
  private struct Drawn: View {
    @Environment(\.widgetFamily) private var family
    let shot: Shot
    var body: some View {
      Group {
        if family == .accessoryCircular {
          RoundFace(icon: "checklist", number: shot.shown.actions == nil ? nil : shot.shown.open)
            .accessibilityElement().accessibilityLabel(shot.words.say("to_do_many", ["n": shot.shown.open]))
        } else {
          ToDoFace(shown: shot.shown, words: shot.words)
        }
      }
      .containerBackground(Color.card, for: .widget)
      .widgetURL(page("actions"))
    }
  }

  var body: some WidgetConfiguration {
    let words = words()
    return StaticConfiguration(kind: "to-do", provider: Shots()) { Drawn(shot: $0) }
      .configurationDisplayName(Text(verbatim: words["to_do"])).description(Text(verbatim: words["to_do_about"]))
      .supportedFamilies([.accessoryRectangular, .accessoryCircular])
  }
}

private struct RecordWidget: Widget {
  var body: some WidgetConfiguration {
    let words = words()
    return StaticConfiguration(kind: "record", provider: Shots()) { shot in
      RoundFace(icon: "mic", first: true)
        .accessibilityElement().accessibilityLabel(shot.words["record"])
        .containerBackground(Color.card, for: .widget).widgetURL(page("record"))
    }
    .configurationDisplayName(Text(verbatim: words["record"])).description(Text(verbatim: words["record_about"]))
    .supportedFamilies([.accessoryCircular])
  }
}

private struct NoteWidget: Widget {
  var body: some WidgetConfiguration {
    let words = words()
    return StaticConfiguration(kind: "note", provider: Shots()) { shot in
      RoundFace(icon: "pencil")
        .accessibilityElement().accessibilityLabel(shot.words["say_note"])
        .containerBackground(Color.card, for: .widget).widgetURL(page("note"))
    }
    .configurationDisplayName(Text(verbatim: words["say_note"])).description(Text(verbatim: words["note_about"]))
    .supportedFamilies([.accessoryCircular])
  }
}
