// The screens before and after a recording: 61 to 63, 74, 75, 78 to 80, 94 and 95 of the mockups.

import SwiftUI

struct WatchView: View {
  @Bindable var model: Model
  @Environment(\.isLuminanceReduced) private var dim

  var body: some View {
    Group {
      // With the wrist down, only the minutes: an answer is for its user. A question goes on being said.
      if let run = model.run, !model.left, dim ? model.path.last != .question : !model.above {
        if dim { Dim(model: model, run: run) } else { During(model: model, run: run) }
      } else {
        pages
      }
    }
    .background(Color.black)
    .environment(\.locale, Locale(identifier: model.words.lang))
  }

  private var pages: some View {
    #if os(watchOS)
      NavigationStack(path: $model.path) { Home(model: model).navigationDestination(for: Place.self) { Page(model: model, place: $0) } }
    #else
      Group { if let place = model.path.last { Page(model: model, place: place) } else { Home(model: model) } }
    #endif
  }
}

private struct Page: View {
  let model: Model
  let place: Place

  var body: some View {
    let words = model.words
    switch place {
    case .before(let meeting): Before(model: model, meeting: meeting)
    case .microphones(let meeting): Microphones(model: model, meeting: meeting)
    case .touch(let meeting): Touch(model: model, meeting: meeting)
    case .note: Note(model: model)
    case .ask: Proposals(model: model)
    case .question: Saying(model: model)
    case .answer(let id): Reply(model: model, id: id)
    case .toDo: Actions(model: model)
    case .report: LastReport(model: model)
    case .sent(let id, let note, let why): Sent(model: model, id: id, note: note, why: why)
    case .said(let text):
      Paper { Line(text, 15).multilineTextAlignment(.center).frame(maxWidth: .infinity) } button: {
        Bottom(words: words["ok"], quiet: true) { model.back() }
      }
    }
  }
}

/// A page that scrolls when it has to, its button always there.
struct Paper<Content: View, Button: View>: View {
  var spacing = 4.0
  @ViewBuilder let content: Content
  @ViewBuilder let button: Button

  var body: some View {
    ScrollView { VStack(spacing: spacing) { content }.padding(.horizontal, 4).padding(.bottom, 4) }
      .safeAreaInset(edge: .bottom, spacing: 2) {
        button.padding(.horizontal, 4)
          .background { LinearGradient(colors: [.black.opacity(0.4), .black], startPoint: .top, endPoint: .center) }
          // What waits lower is not seen between the button and the bottom of the screen.
          .background(alignment: .bottom) { Color.black.frame(height: 60).offset(y: 60) }
      }
      .toTheBottom()
  }
}

// MARK: home, 61

private struct Home: View {
  let model: Model

  var body: some View {
    TimelineView(.periodic(from: .now, by: 20)) { time in
      let now = Int(time.date.timeIntervalSince1970)
      let (words, state) = (model.words, model.state)
      ScrollView {
        VStack(spacing: 4) {
          if let run = model.run { Under(model: model, run: run) } else { record(words, now) }
          if state.rev == 0 { Line(words["never"], 13, .regular, .soft).multilineTextAlignment(.center).padding(.vertical, 4) }
          if state.rev != 0, state.actions != nil {
            Row { model.open(.toDo) } content: {
              HStack(spacing: 10) {
                icon("checklist")
                Line(words[state.open == 0 ? "nothing" : "to_do"])
                Spacer(minLength: 0)
                if state.open > 0 { Line("\(state.open)", 15, .regular, .soft) }
              }
            }
          }
          if state.mic, model.run == nil { Row { model.startNote() } content: { HStack(spacing: 10) { icon("pencil"); Line(words["say_note"], lines: 2) } } }
          if state.report != nil { Row { model.open(.report) } content: { HStack(spacing: 10) { icon("doc.text"); Line(words["last_report"], lines: 2) } } }
          if let waits = words.waiting(model.waiting) { Line(waits, 13, .regular, .soft).padding(.vertical, 4) }
        }
        .padding(.horizontal, 2)
      }
    }
    .top("Khairan")
  }

  private func icon(_ name: String) -> some View { Image(systemName: name).sized(15, .medium).foregroundStyle(Color.green).frame(width: 20).accessibilityHidden(true) }

  private func record(_ words: Words, _ now: Int) -> some View {
    let next = model.state.next(now)
    return Button { model.open(.before(next)) } label: {
      VStack(alignment: .leading, spacing: 3) {
        HStack(spacing: 8) {
          Image(systemName: "mic").sized(14, .medium).frame(width: 28, height: 28).background(.white.opacity(0.16), in: .circle).accessibilityHidden(true)
          Line(words["record"], 16, .semibold, .white, lines: 1).minimumScaleFactor(0.67)
        }
        // Under both, or the name of a meeting is cut on a small watch.
        Line(
          next.map { words.say("next", ["title": $0.secret ? words["secret_meeting"] : $0.title, "when": words.at($0, now, .current)]) } ?? words["new_meeting"],
          13, .regular, .white.opacity(0.85), lines: 3)
      }
      .frame(maxWidth: .infinity, alignment: .leading)
      .foregroundStyle(.white)
      .padding(10)
      .frame(minHeight: 58)
      .background(.main, in: .rect(cornerRadius: 22))
    }
    .buttonStyle(Pressed())
  }
}

/// The recording goes on under another page.
private struct Under: View {
  let model: Model
  let run: Run

  var body: some View {
    Row { model.left = false } content: {
      VStack(alignment: .leading, spacing: 1) {
        Line(model.words[run.paused == nil ? "recording" : "paused"], 13, .medium, run.paused == nil ? .liveWords : .amber)
        Line(run.shown(model.words), 15, .semibold, lines: 2)
      }
    }
  }
}

extension Run {
  func shown(_ words: Words) -> String { secret ? words["secret"] : title.isEmpty ? words["meeting"] : title }
}

// MARK: before, 62, 78 and 94

private struct Before: View {
  /// More than this waits here: it is said before another one starts.
  private static let much = 3 * 3_600.0
  let model: Model
  let meeting: Coming?
  @Environment(\.dynamicTypeSize) private var text
  private var large: Bool { text.isAccessibilitySize }

  var body: some View {
    let (words, own, secret) = (model.words, model.own(meeting), meeting?.secret == true)
    Paper {
      VStack(alignment: .leading, spacing: 0) {
        Line(secret ? words["secret_meeting"] : meeting?.title ?? words["new_meeting"], 16, .semibold, lines: 2)
        if large { warn }
        if !model.near { Line(words["away"], 13, .regular, .amber) } else if let meeting { Line(words.place(meeting, .current), 13, .regular, .soft, lines: 2) }
      }
      .frame(maxWidth: .infinity, alignment: .leading)
      .padding(.leading, 6)
      // Before the choice of the microphone: it is the sentence of this page to be seen, whatever the title; right under it when
      // the words are large.
      if !large { warn.frame(maxWidth: .infinity, alignment: .leading).padding(.leading, 6) }
      if secret || !model.state.mic {
        Line(words[secret ? "secret_phone" : "phone_only"], 14).multilineTextAlignment(.center)
      } else {
        Row { model.open(.microphones(meeting)) } content: {
          HStack(spacing: 4) {
            Image(systemName: "mic").sized(15, .medium).padding(.trailing, 3).foregroundStyle(Color.green).accessibilityHidden(true)
            ViewThatFits(in: .horizontal) {
              HStack(spacing: 4) {
                Line(words["mic"], 14, lines: 1)
                Spacer(minLength: 0)
                Line(words[own ? "watch" : "with_mic_phone_short"], 14, .regular, .soft, lines: 1)
              }
              VStack(alignment: .leading, spacing: 0) {
                Line(words["mic"], 13, .regular, .soft, lines: 1)
                Line(words[own ? "watch" : "with_mic_phone_short"], 14, lines: 1)
              }
            }
            Spacer(minLength: 0)
            // Far from the phone there is nothing to choose: it only says which one.
            if model.chooses(meeting) { Image(systemName: "chevron.right").sized(11, .semibold).foregroundStyle(Color.soft).accessibilityHidden(true) }
          }
        }
        .allowsHitTesting(model.chooses(meeting))
      }
      if own, model.waiting.seconds > Before.much {
        soft(words.say("much_waits", ["time": words.long(model.waiting.seconds)]))
      } else if own, !model.near {
        soft(words["nowhere_else"])
      }
    } button: {
      Bottom(words: words["start"]) { model.start(meeting) }.disabled(model.busy || !(own || model.near))
    }
    .top("")
  }

  private func soft(_ text: String) -> some View { Line(text, 13, .regular, .soft).multilineTextAlignment(.center) }

  @ViewBuilder private var warn: some View { if model.state.warn { Line(model.words["warn"], 13) } }
}

private struct Microphones: View {
  let model: Model
  let meeting: Coming?

  var body: some View {
    let (words, own) = (model.words, model.own(meeting))
    ScrollView {
      VStack(spacing: 4) {
        ForEach([true, false], id: \.self) { watch in
          Row(chosen: watch == own) {
            model.ownChosen = watch
            model.back()
          } content: {
            HStack(spacing: 10) {
              Image(systemName: watch ? "applewatch" : "iphone").sized(16, .medium).foregroundStyle(Color.green).frame(width: 20).accessibilityHidden(true)
              VStack(alignment: .leading, spacing: 0) {
                Line(words[watch ? "watch" : "with_mic_phone_short"], 15, .semibold)
                Line(words[watch ? "watch_more" : "phone_more"], 13, .regular, .soft)
              }
            }
            .padding(.vertical, 7)
          }
          .accessibilityAddTraits(watch == own ? .isSelected : [])
        }
      }
    }
    .top("")
  }
}

// MARK: the phone waits to be touched, 63

private struct Touch: View {
  let model: Model
  let meeting: Coming?

  var body: some View {
    let words = model.words
    let cancel = Bottom(words: words["cancel"], quiet: true) { model.forgetStart() }.disabled(model.busy)
    let own = model.state.mic && meeting?.secret != true
    Paper {
      Line(words["touch"], 16, .semibold).multilineTextAlignment(.center)
      Line(words["touch_more"], 13, .regular, .soft).multilineTextAlignment(.center)
      if own { cancel }
    } button: {
      if own { Bottom(words: words["with_watch"], icon: "mic") { model.start(meeting) }.disabled(model.busy) } else { cancel }
    }
    .top("")
  }
}

// MARK: a note, 80

private struct Note: View {
  let model: Model

  var body: some View {
    let words = model.words
    VStack(spacing: 4) {
      Spacer(minLength: 0)
      Heard(model: model, on: model.note)
      Spacer(minLength: 0)
      if model.note {
        Bottom(words: words["finish"], icon: "checkmark") { model.finishNote() }.disabled(model.busy)
      } else {
        Bottom(words: words["start"], icon: "mic") { model.startNote() }.disabled(model.busy)
      }
    }
    .padding(.horizontal, 4)
    .toTheBottom()
    // Going back ends it: nothing said is ever thrown away by a gesture.
    .onDisappear { if model.note { model.finishNote() } }
    .top(words["note"])
  }
}

// MARK: what was recorded goes to the phone, 79 and 95

private struct Sent: View {
  let model: Model
  let id: String
  let note: Bool
  let why: String?

  var body: some View {
    let (words, gone, time) = (model.words, model.gone(id), model.words.long(model.kept[id] ?? 0))
    let reason = why.map { words["\($0)_stop"] }
    Paper {
      if gone {
        Seal(icon: "checkmark", size: 34)
        title(words[note ? "note_sent" : "sent"])
        if let reason { soft(reason) }
      } else if model.near && !model.waiting.full {
        Journey(words: words)
        title(words["sending"])
        soft(reason ?? words["sending_more"])
      } else {
        Seal(icon: "applewatch", size: 34)
        title(note ? words["note_kept"] : reason ?? (time == words.long(60) ? words["kept_one"] : words.say("kept", ["time": time])))
        soft(words[model.near ? "phone_full" : "kept_open"])
      }
    } button: {
      Bottom(words: words["ok"], quiet: true) { model.home() }
    }
    .task(id: gone) {
      guard gone else { return }
      model.said(id)
      // Why it stopped by itself is left to read.
      guard why == nil else { return }
      try? await Task.sleep(for: .seconds(2.5))
      if model.path.last == .sent(id: id, note: note, why: why) { model.home() }
    }
    .top("")
  }

  private func title(_ text: String) -> some View { Line(text, 15, .semibold).multilineTextAlignment(.center) }
  private func soft(_ text: String) -> some View { Line(text, 13, .regular, .soft).multilineTextAlignment(.center) }
}

/// From the watch to the phone.
struct Journey: View {
  let words: Words

  var body: some View {
    HStack(spacing: 8) {
      Image(systemName: "applewatch").sized(21)
      Capsule().fill(Color.raised).frame(width: 38, height: 4).overlay(alignment: .leading) { Capsule().fill(Color.green).frame(width: 24, height: 4) }
      Image(systemName: "iphone").sized(21)
    }
    .foregroundStyle(Color.green).padding(.vertical, 1).accessibilityHidden(true)
  }
}

// MARK: actions, 74, and the last report, 75

private struct Actions: View {
  let model: Model

  var body: some View {
    let words = model.words
    ScrollView {
      VStack(spacing: 4) {
        if let actions = model.state.actions {
          if actions.isEmpty { Line(words["nothing"], 15, .regular, .soft).padding(.top, 30) }
          ForEach(actions) { Action(model: model, action: $0) }
        } else {
          Line(words["off"], 13, .regular, .soft).multilineTextAlignment(.center).padding(.top, 20)
        }
      }
    }
    .onDisappear { model.wrist.turned() }
    .top(words["to_do"])
  }
}

private struct Action: View {
  let model: Model
  let action: ToDo

  var body: some View {
    let (words, done) = (model.words, model.ticks[action.id] == true)
    let due = words.due(action.due, today: Words.today())
    Row { model.tick(action) } content: {
      HStack(spacing: 9) {
        Image(systemName: done ? "checkmark.circle.fill" : "circle").font(.system(size: 22)).foregroundStyle(done ? Color.green : .soft)
        VStack(alignment: .leading, spacing: 0) {
          Line(action.text, 14, .medium, done ? .soft : .words, lines: 6)
          if let due { Line(due.text, 13, .regular, due.late ? .liveWords : .soft) }
        }
      }
      .padding(.vertical, 6)
    }
    .accessibilityElement(children: .ignore)
    .accessibilityLabel([words[done ? "take_back" : "tick"], action.text, due?.text].compactMap(\.self).joined(separator: ", "))
    .accessibilityAddTraits(.isButton)
  }
}

private struct LastReport: View {
  let model: Model

  var body: some View {
    let words = model.words
    ScrollView {
      VStack(alignment: .leading, spacing: 4) {
        if let report = model.state.report {
          Line(report.title, 16, .semibold, lines: 3)
          Line(
            [words.long(Double(report.minutes) * 60), report.project.map { words.say("project", ["name": $0]) }].compactMap(\.self).joined(separator: ", "), 13, .regular, .soft)
          if !report.brief.isEmpty {
            Line(words["brief"], 13, .semibold, .green).padding(.top, 2)
            Line(report.brief, 15)
          }
          ForEach(report.actions) { Action(model: model, action: $0) }
        } else {
          Line(words[model.state.meetings == nil ? "off" : "nothing_yet"], 14, .regular, .soft).multilineTextAlignment(.center).frame(maxWidth: .infinity).padding(.top, 24)
        }
      }
      .padding(.horizontal, 4)
    }
    .onDisappear { model.wrist.turned() }
    .top("")
  }
}
