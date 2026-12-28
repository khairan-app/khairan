// The widgets of the home screen, of the lock screen and of the Control Centre. They draw what the app wrote for them, and
// start nothing.

import AppIntents
import SwiftUI
import WidgetKit

// MARK: What they are

struct NextMeeting: Widget {
  var body: some WidgetConfiguration {
    StaticConfiguration(kind: "next", provider: Shots()) { shot in
      Themed(shot: shot) { NextTile(shot: shot) }.widgetURL(NextTile.leads(shot))
    }
    .configurationDisplayName("next.name")
    .description("next.about")
    .supportedFamilies([.systemSmall, .accessoryInline, .accessoryRectangular])
    .contentMarginsDisabled()
  }
}

struct NewNote: Widget {
  var body: some WidgetConfiguration {
    StaticConfiguration(kind: "note", provider: Shots()) { shot in
      NoteTile(shot: shot).widgetURL(address("new"))
    }
    .configurationDisplayName("note.name")
    .description("note.about")
    .supportedFamilies([.systemSmall, .accessoryCircular])
    .contentMarginsDisabled()
  }
}

struct ToDo: Widget {
  var body: some WidgetConfiguration {
    StaticConfiguration(kind: "todo", provider: Shots()) { shot in
      Themed(shot: shot) { ToDoTile(shot: shot) }.widgetURL(address("actions"))
    }
    .configurationDisplayName("todo.name")
    .description("todo.about")
    .supportedFamilies([.systemMedium])
    .contentMarginsDisabled()
  }
}

struct Record: Widget {
  var body: some WidgetConfiguration {
    StaticConfiguration(kind: "record", provider: Shots()) { shot in
      Circled(symbol: "microphone.fill", says: shot.seen?.glance.word("record")).widgetURL(address("before"))
    }
    .configurationDisplayName("record.name")
    .description("record.about")
    .supportedFamilies([.accessoryCircular])
  }
}

struct RecordControl: ControlWidget {
  var body: some ControlWidgetConfiguration {
    StaticControlConfiguration(kind: "app.khairan.mobile.record") {
      ControlWidgetButton(action: OpenKhairan("before")) { Label("record.name", systemImage: "microphone.fill") }
    }
    .displayName("record.name")
    .description("record.about")
  }
}

struct NoteControl: ControlWidget {
  var body: some ControlWidgetConfiguration {
    StaticControlConfiguration(kind: "app.khairan.mobile.note") {
      ControlWidgetButton(action: OpenKhairan("new")) { Label("note.name", systemImage: "square.and.pencil") }
    }
    .displayName("note.name")
    .description("note.about")
  }
}

/// Where a touch outside the buttons leads: read by the app itself (`outside.rs`), and declared to no other.
func address(_ open: String, _ id: String? = nil) -> URL? {
  var to = URLComponents()
  to.scheme = "khairan"
  to.host = "open"
  to.queryItems = [.init(name: "open", value: open)] + (id.map { [.init(name: "id", value: $0)] } ?? [])
  return to.url
}

// MARK: How they look

/// The colours of the app. `plain`: those of the user, who tinted their screen, or of the lock screen.
struct Look {
  let dark: Bool
  let plain: Bool

  private func of(_ light: UInt32, _ dark: UInt32, _ plain: Color = .primary) -> Color {
    if self.plain { return plain }
    let c = self.dark ? dark : light
    return Color(red: Double(c >> 16 & 255) / 255, green: Double(c >> 8 & 255) / 255, blue: Double(c & 255) / 255)
  }

  var card: Color { of(0xfdfefc, 0x1a231f) }
  var text: Color { of(0x15211c, 0xeaf0ec) }
  var soft: Color { of(0x495952, 0xadbdb5, .primary.opacity(0.85)) }
  var accent: Color { of(0x104e3a, 0x7fd4b0) }
  var late: Color { of(0xb3261e, 0xff8a8e) }
  var line: Color { of(0x5c6e66, 0x8a9b93, .secondary) }
}

extension EnvironmentValues {
  @Entry var look = Look(dark: false, plain: false)
}

/// The language and the light or dark of the app's own settings, whatever those of the phone.
struct Themed<Content: View>: View {
  @Environment(\.colorScheme) private var scheme
  @Environment(\.widgetRenderingMode) private var mode
  @Environment(\.showsWidgetContainerBackground) private var hasCard
  let shot: Shot
  @ViewBuilder let content: Content

  var body: some View {
    let look = Look(dark: hasCard ? dark : true, plain: mode != .fullColor)
    content
      .environment(\.look, look)
      .environment(\.locale, shot.seen?.locale ?? .autoupdatingCurrent)
      .containerBackground(look.card, for: .widget)
  }

  private var dark: Bool {
    switch shot.seen?.glance.theme {
    case "light": false
    case "dark": true
    default: scheme == .dark
    }
  }
}

extension Seen {
  /// The language of the app, and the clock of the phone: 12 or 24 hours.
  var locale: Locale {
    var parts = Locale.Components(locale: .autoupdatingCurrent)
    parts.languageComponents.languageCode = .init(glance.lang)
    parts.hourCycle = Locale.autoupdatingCurrent.hourCycle
    return Locale(components: parts)
  }

  func name(_ day: Day) -> String {
    switch day {
    case .today: glance.word("today")
    case .tomorrow: glance.word("tomorrow")
    case .yesterday: glance.word("yesterday")
    case .near(let date): date.formatted(Date.FormatStyle(locale: locale).weekday(.wide))
    case .far(let date): date.formatted(Date.FormatStyle(locale: locale).day().month(.abbreviated))
    }
  }
}

extension String {
  /// « lundi » at the head of a widget is « Lundi ».
  var capital: String { prefix(1).uppercased() + dropFirst() }
}

/// The largest text with which nothing is cut, up to the size of the user.
struct Fitted<Content: View>: View {
  private static var sizes: [DynamicTypeSize] { [.accessibility3, .accessibility1, .xxxLarge, .xLarge, .large, .medium, .xSmall] }
  @ViewBuilder let content: Content

  var body: some View {
    ViewThatFits(in: .vertical) {
      ForEach(Self.sizes, id: \.self) { content.dynamicTypeSize(...$0) }
    }
  }
}

struct Sized: ViewModifier {
  @ScaledMetric private var size: CGFloat
  private let weight: Font.Weight

  init(_ size: CGFloat, _ weight: Font.Weight, _ style: Font.TextStyle) {
    _size = ScaledMetric(wrappedValue: size, relativeTo: style)
    self.weight = weight
  }

  func body(content: Content) -> some View { content.font(.system(size: size, weight: weight)) }
}

extension View {
  func size(_ size: CGFloat, _ weight: Font.Weight = .regular, as style: Font.TextStyle = .footnote) -> some View { modifier(Sized(size, weight, style)) }
}

struct Round: View {
  @Environment(\.look) private var look
  let symbol: String
  var stops = false

  var body: some View {
    Image(systemName: symbol)
      .font(.system(size: stops ? 15 : 19, weight: .medium))
      .foregroundStyle(look.plain ? Color.primary : .white)
      .frame(width: 44, height: 44)
      .background(ink, in: .circle)
  }

  private var ink: AnyShapeStyle {
    // One colour for all on a tinted screen: the symbol would not be seen on a full circle.
    if look.plain { return AnyShapeStyle(Color.primary.opacity(0.2)) }
    if stops { return AnyShapeStyle(Color.stop) }
    return AnyShapeStyle(LinearGradient(colors: [Color(red: 0.114, green: 0.439, blue: 0.333), Color(red: 0.075, green: 0.345, blue: 0.259)], startPoint: .top, endPoint: .bottom))
  }
}

struct Circled: View {
  let symbol: String
  let says: String?

  var body: some View {
    ZStack {
      AccessoryWidgetBackground()
      Image(systemName: symbol).font(.system(size: 24, weight: .medium)).widgetAccentable()
    }
    .accessibilityElement()
    .accessibilityLabel(says.map { Text($0) } ?? Text("record.name"))
    .containerBackground(.clear, for: .widget)
  }
}

// MARK: The next meeting

struct NextTile: View {
  @Environment(\.widgetFamily) private var family
  @Environment(\.look) private var look
  let shot: Shot

  static func leads(_ shot: Shot) -> URL? {
    switch shot.seen?.top {
    case .live, .gone: address("recording")
    case .meeting(let m): address("meeting", m.key)
    case .closed: address("calendar")
    default: address("today")
    }
  }

  var body: some View {
    switch family {
    case .accessoryInline: inline
    case .accessoryRectangular: rectangle
    default: tile
    }
  }

  // MARK: Words

  private var title: Text {
    guard let seen = shot.seen else { return Text(shot.isNever ? "never" : "locked") }
    return switch seen.top {
    case .live(let live), .gone(let live): Text(live.title)
    case .meeting(let m): Text(m.title)
    case .none, .closed: Text(seen.glance.word("no_meeting"))
    case .later: Text(seen.glance.word("later"))
    }
  }

  /// « Dans 25 minutes », that the system keeps right by itself.
  private func when(_ m: Glance.Meeting, _ seen: Seen) -> Text {
    switch seen.when(m) {
    case .now: return Text(seen.glance.word("now"))
    case .day(let day): return Text(seen.name(day).capital)
    case .soon:
      // The minute that has begun counts.
      let left = Text(.currentDate, format: SystemFormatStyle.DateOffset(to: m.start.addingTimeInterval(59), allowedFields: [.hour, .minute], maxFieldCount: 1, sign: .never))
      let parts = seen.glance.word("in").components(separatedBy: "{time}")
      return Text("\(parts.first ?? "")\(left)\(parts.count > 1 ? parts[1] : "")")
    }
  }

  private func place(_ m: Glance.Meeting, _ seen: Seen) -> Text {
    let hour = Text(m.start, style: .time)
    let place = m.call.map { seen.glance.word("computer", ["app": $0]) } ?? m.place
    return place.map { Text("\(hour), \($0)") } ?? hour
  }

  private func clock(_ live: Glance.Live) -> Text {
    if live.paused { return Text(Duration.seconds(live.recorded), format: .time(pattern: live.recorded < 3600 ? .minuteSecond(padMinuteToLength: 2) : .hourMinuteSecond)) }
    return Text(timerInterval: live.since...live.since.addingTimeInterval(24 * 3600), countsDown: false)
  }

  // MARK: The home screen

  private var tile: some View {
    ZStack(alignment: .bottomTrailing) {
      Fitted { words }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
      button
    }
    .padding(.init(top: 14, leading: 15, bottom: 12, trailing: 12))
  }

  private var words: some View {
    VStack(alignment: .leading, spacing: 0) {
      HStack(spacing: 5) {
        header.size(13, .semibold).lineLimit(1).minimumScaleFactor(0.6)
        Spacer(minLength: 4)
        Image(systemName: isLive ? "microphone" : "calendar").size(14, .medium).dynamicTypeSize(...DynamicTypeSize.xLarge).foregroundStyle(look.accent).padding(.trailing, 3).accessibilityHidden(true)
      }
      .widgetAccentable()
      title.size(18, .semibold, as: .headline).foregroundStyle(look.text).lineLimit(lines).minimumScaleFactor(0.85).privacySensitive().padding(.top, 6)
      about.size(13).foregroundStyle(look.soft).padding(.top, 3).padding(.trailing, 3)
      // The place of the button.
      Color.clear.frame(height: button == nil ? 0 : 42)
    }
  }

  private var isLive: Bool {
    switch shot.seen?.top {
    case .live, .gone: true
    default: false
    }
  }

  private var lines: Int {
    switch shot.seen?.top {
    case .meeting, .live, .gone: 2
    default: 4
    }
  }

  @ViewBuilder private var header: some View {
    switch shot.seen?.top {
    case .live(let live):
      HStack(spacing: 6) {
        Circle().fill(live.paused ? look.soft : look.late).frame(width: 8, height: 8)
        clock(live).monospacedDigit().foregroundStyle(live.paused ? look.soft : look.late)
      }
    case .meeting(let m): when(m, shot.seen!).foregroundStyle(look.accent)
    case .gone: Text(shot.seen?.glance.word("recording") ?? "").foregroundStyle(look.accent)
    case nil: Text(verbatim: "Khairan").foregroundStyle(look.accent)
    default: Text(shot.seen?.glance.word("next") ?? "").foregroundStyle(look.accent)
    }
  }

  @ViewBuilder private var about: some View {
    if let seen = shot.seen {
      switch seen.top {
      case .live(let live): Text(seen.glance.word(live.paused ? "paused" : "recording")).lineLimit(1)
      case .gone: Text(seen.glance.word("gone")).lineLimit(4).fixedSize(horizontal: false, vertical: true)
      case .meeting(let m): place(m, seen).lineLimit(m.call == nil ? 1 : 2).privacySensitive()
      case .closed: Text(seen.glance.word("calendar")).foregroundStyle(look.accent).fontWeight(.semibold).lineLimit(2)
      case .none, .later: EmptyView()
      }
    }
  }

  private var button: AnyView? {
    guard let seen = shot.seen else { return nil }
    switch seen.top {
    case .live:
      return AnyView(Button(intent: StopRecording()) { Round(symbol: "stop.fill", stops: true) }.buttonStyle(.plain).accessibilityLabel(seen.glance.word("stop")))
    case .gone: return nil
    // A phone does not hear a call: the computer records it.
    case .meeting(let m) where m.call != nil: return nil
    case .meeting(let m): return record(m.key, seen.glance.word("record_this", ["title": m.title]))
    default: return record(nil, seen.glance.word("record"))
    }
  }

  private func record(_ key: String?, _ says: String) -> AnyView {
    AnyView(Button(intent: OpenKhairan("before", key)) { Round(symbol: "microphone.fill") }.buttonStyle(.plain).accessibilityLabel(says))
  }

  // MARK: The lock screen

  /// One line: the hour first, that a long title never cuts.
  private var inline: some View {
    Label {
      if let seen = shot.seen {
        switch seen.top {
        case .meeting(let m): Text("\(Text(m.start, style: .time)) \(Text(m.title))").privacySensitive()
        case .live(let live): Text("\(clock(live)) \(Text(live.title))").privacySensitive()
        default: title
        }
      } else {
        title
      }
    } icon: {
      Image(systemName: isLive ? "microphone.fill" : "calendar")
    }
    .containerBackground(.clear, for: .widget)
  }

  private var rectangle: some View {
    VStack(alignment: .leading, spacing: 1) {
      title.font(.headline).lineLimit(alone ? 3 : 1).minimumScaleFactor(0.85).widgetAccentable().privacySensitive()
      if let seen = shot.seen {
        switch seen.top {
        case .meeting(let m):
          place(m, seen).font(.subheadline).lineLimit(1).minimumScaleFactor(0.75).privacySensitive()
          when(m, seen).font(.subheadline).foregroundStyle(.secondary).lineLimit(1).minimumScaleFactor(0.8)
        case .live(let live):
          Text(seen.glance.word(live.paused ? "paused" : "recording")).font(.subheadline).lineLimit(1)
          clock(live).font(.subheadline).monospacedDigit().foregroundStyle(.secondary).lineLimit(1)
        case .gone: Text(seen.glance.word("gone")).font(.subheadline).lineLimit(2).minimumScaleFactor(0.8)
        default: EmptyView()
        }
      }
    }
    .dynamicTypeSize(...DynamicTypeSize.large)
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    .containerBackground(.clear, for: .widget)
  }

  private var alone: Bool {
    switch shot.seen?.top {
    case .meeting, .live, .gone: false
    default: true
    }
  }
}

extension Shot {
  var isNever: Bool { if case .never = what { true } else { false } }
}

// MARK: A new note

struct NoteTile: View {
  @Environment(\.widgetFamily) private var family
  @Environment(\.widgetRenderingMode) private var mode
  let shot: Shot

  private func word(_ key: String, _ otherwise: LocalizedStringKey) -> Text { shot.seen.map { Text($0.glance.word(key)) } ?? Text(otherwise) }

  var body: some View {
    if family == .accessoryCircular {
      Circled(symbol: "square.and.pencil", says: shot.seen?.glance.word("new_note"))
    } else {
      tile
    }
  }

  private var tile: some View {
    VStack(spacing: 0) {
      Fitted {
        VStack(alignment: .leading, spacing: 6) {
          HStack {
            word("new_note", "note.name").size(13, .semibold).foregroundStyle(plain ? Color.primary : Color(red: 0.92, green: 0.98, blue: 0.95)).lineLimit(1).minimumScaleFactor(0.7)
            Spacer(minLength: 4)
            Image(systemName: "square.and.pencil").size(14, .medium).foregroundStyle(plain ? Color.primary : Color(red: 0.92, green: 0.98, blue: 0.95)).dynamicTypeSize(...DynamicTypeSize.xLarge).padding(.trailing, 3).accessibilityHidden(true)
          }
          .widgetAccentable()
          word("write", "note.write").size(18, .semibold, as: .headline).foregroundStyle(plain ? Color.primary : .white).lineLimit(2).minimumScaleFactor(0.6)
        }
      }
      // Larger, « quelque chose » no longer fits in the width.
      .dynamicTypeSize(...DynamicTypeSize.xLarge)
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
      .padding(.leading, 3)
      HStack(spacing: 8) {
        pill("checklist", "list", "note.list")
        pill("camera", "photo", "note.photo")
      }
    }
    .padding(.init(top: 14, leading: 12, bottom: 12, trailing: 12))
    .containerBackground(for: .widget) {
      LinearGradient(colors: [Color(red: 0.114, green: 0.439, blue: 0.333), Color(red: 0.06, green: 0.28, blue: 0.21)], startPoint: .top, endPoint: .bottom)
    }
  }

  private var plain: Bool { mode != .fullColor }

  private func pill(_ symbol: String, _ open: String, _ otherwise: LocalizedStringKey) -> some View {
    Button(intent: OpenKhairan(open)) {
      Image(systemName: symbol).font(.system(size: 18, weight: .medium)).foregroundStyle(plain ? Color.primary : .white)
        .frame(maxWidth: .infinity, minHeight: 44).background((plain ? Color.primary : .white).opacity(0.17), in: .capsule)
    }
    .buttonStyle(.plain)
    .accessibilityLabel(word(open, otherwise))
  }
}

// MARK: The actions

struct ToDoTile: View {
  @Environment(\.look) private var look
  @Environment(\.dynamicTypeSize) private var textSize
  let shot: Shot

  var body: some View {
    if let seen = shot.seen {
      let lines = Array(seen.lines.prefix(3))
      if lines.isEmpty { alone(Text(seen.glance.word("nothing")), Text(seen.glance.word("to_do"))) } else { list(lines, seen) }
    } else {
      alone(Text(shot.isNever ? "never" : "locked"), Text(verbatim: "Khairan"))
    }
  }

  private func alone(_ text: Text, _ name: Text) -> some View {
    VStack(alignment: .leading, spacing: 0) {
      name.size(13, .semibold).foregroundStyle(look.accent).widgetAccentable()
      Spacer(minLength: 0)
      text.size(17, as: .body).foregroundStyle(look.soft).lineLimit(3).minimumScaleFactor(0.7).frame(maxWidth: .infinity)
      Spacer(minLength: 0)
    }
    .padding(.init(top: 14, leading: 15, bottom: 26, trailing: 15))
  }

  private func list(_ lines: [Seen.Line], _ seen: Seen) -> some View {
    VStack(spacing: 0) {
      HStack {
        Text(seen.glance.word("to_do")).size(13, .semibold).foregroundStyle(look.accent).widgetAccentable()
        Spacer()
        Text(seen.open == 1 ? seen.glance.word("open_one") : seen.glance.word("open_many", ["n": String(seen.open)])).size(13).foregroundStyle(look.soft)
      }
      .lineLimit(1)
      .dynamicTypeSize(...DynamicTypeSize.accessibility1)
      .padding(.horizontal, 15)
      // As many as the size of the text leaves whole.
      ViewThatFits(in: .vertical) {
        ForEach(Array(stride(from: lines.count, to: 0, by: -1)), id: \.self) { rows(Array(lines.prefix($0)), seen) }
      }
      .dynamicTypeSize(...DynamicTypeSize.accessibility1)
      .frame(maxHeight: .infinity, alignment: .top)
    }
    .padding(.init(top: 13, leading: 0, bottom: 4, trailing: 0))
  }

  private func rows(_ lines: [Seen.Line], _ seen: Seen) -> some View {
    VStack(spacing: 0) {
      ForEach(lines, id: \.action.id) { row($0, seen) }
      if !textSize.isAccessibilitySize { ForEach(lines.count..<3, id: \.self) { _ in Color.clear.frame(minHeight: 0, maxHeight: 44) } }
    }
  }

  private func row(_ line: Seen.Line, _ seen: Seen) -> some View {
    HStack(spacing: 0) {
      Button(intent: TickAction(line.action.id, done: !line.done)) { Box(look: look, on: line.done) }
        .buttonStyle(.plain)
        .accessibilityLabel("\(seen.glance.word(line.done ? "take_back" : "tick")), \(line.action.text)")
      Text(line.action.text).size(15, as: .subheadline).strikethrough(line.done).foregroundStyle(line.done ? look.soft : look.text).lineLimit(2).minimumScaleFactor(0.85)
        .privacySensitive()
        .frame(maxWidth: .infinity, alignment: .leading)
      if let due = due(line.action, seen) {
        let late = seen.isLate(line.action) && !line.done
        let said = late ? seen.glance.word("overdue", ["day": due]) : ""
        // « lundi » is the last one or the next one: the colour alone would say which.
        (late ? Text("\(Image(systemName: "exclamationmark.triangle")) \(due)") : Text(due)).size(13, late ? .semibold : .regular)
          .foregroundStyle(late ? look.late : look.soft).lineLimit(1).padding(.leading, 8).layoutPriority(1)
          .accessibilityLabel(said.isEmpty ? due : said)
      }
    }
    .padding(.trailing, 15)
    .frame(minHeight: 34, maxHeight: textSize.isAccessibilitySize ? .infinity : 44)
  }

  private func due(_ action: Glance.Action, _ seen: Seen) -> String? {
    guard let date = seen.date(action.due) else { return action.due.map { String($0.prefix(18)) } }
    let name = seen.name(seen.day(date))
    return seen.glance.lang == "fr" ? name.prefix(1).lowercased() + name.dropFirst() : name
  }
}

struct Box: View {
  let look: Look
  let on: Bool

  var body: some View {
    ZStack {
      if on {
        RoundedRectangle(cornerRadius: 6.5).fill(look.plain ? Color.primary.opacity(0.25) : Color(red: 0.075, green: 0.345, blue: 0.259))
        Image(systemName: "checkmark").font(.system(size: 12, weight: .bold)).foregroundStyle(look.plain ? Color.primary : .white)
      } else {
        RoundedRectangle(cornerRadius: 6.5).strokeBorder(look.line, lineWidth: 1.5)
      }
    }
    .frame(width: 21, height: 21)
    .frame(width: 46)
    .frame(maxHeight: .infinity)
    .contentShape(.rect)
  }
}
