// A question to the AI of the user's computer, about what the phone records: 76 and 77 of the mockups.

import SwiftUI

/// What to ask, 76.
struct Proposals: View {
  let model: Model
  @Environment(\.dynamicTypeSize) private var text

  var body: some View {
    let (words, by) = (model.words, model.state.ask)
    Group {
      if by?.agreed == false {
        Paper {
          // Large words need its room.
          if !text.isAccessibilitySize { Seal(icon: "iphone", size: 34) }
          Line(words["agree"], 15, .semibold).multilineTextAlignment(.center)
          Line(words["agree_more"], 13, .regular, .soft).multilineTextAlignment(.center)
        } button: {
          Bottom(words: words["ok"], quiet: true) { model.back() }
        }
      } else {
        // The proposed ones come after five minutes.
        TimelineView(.periodic(from: .now, by: 5)) { _ in
          Paper {
            if !model.near {
              Line(words["away"], 13, .regular, .amber).multilineTextAlignment(.center)
            } else if let by, !by.near {
              Line(words.say("computer_away", ["name": by.by]), 13, .regular, .amber).multilineTextAlignment(.center)
              Line(words["leaves_later"], 13, .regular, .soft).multilineTextAlignment(.center)
            }
            if model.proposes {
              Row { model.ask("five") } content: { Line(words["ask_five"], lines: 3) }
              Row { model.ask("open") } content: { Line(words["ask_open"], lines: 3) }
            } else if model.already.isEmpty {
              Line(words["ask_about"], 16, .semibold).multilineTextAlignment(.center).padding(.top, 14)
            }
            ForEach(model.already) { asked in Row { model.show(asked.id) } content: { Already(words: words, asked: asked) } }
          } button: {
            if model.state.mic { Bottom(words: words["dictate"], icon: "mic") { model.startQuestion() } }
          }
        }
        .disabled(model.busy)
      }
    }
    .top(words["ask"])
  }
}

/// One that was put already.
private struct Already: View {
  let words: Words
  let asked: Asked

  var body: some View {
    let done = asked.state == "done"
    VStack(alignment: .leading, spacing: 0) {
      Line(asked.text ?? words["question"], 14, .regular, .words, lines: 2)
      Line(words[done ? "answer_ready" : asked.over ? "unanswered" : "searching"], 13, .regular, done ? .green : .soft, lines: 2)
    }
    .padding(.vertical, 5)
  }
}

/// It is being said. Only « Envoyer » sends it: going back gives it up.
struct Saying: View {
  let model: Model

  var body: some View {
    let words = model.words
    VStack(spacing: 4) {
      Spacer(minLength: 0)
      Heard(model: model, on: model.saying == "question", cut: model.cut)
      Spacer(minLength: 0)
      Bottom(words: words["send"], icon: "arrow.up") { model.sendQuestion() }.disabled(model.busy)
    }
    .padding(.horizontal, 4)
    .toTheBottom()
    .onDisappear { model.drop() }
    .top(words["question"])
  }
}

/// How long the user has been speaking, and that they are heard; or `cut`: why they no longer are.
struct Heard: View {
  let model: Model
  let on: Bool
  var cut: String?

  var body: some View {
    TimelineView(.periodic(from: .now, by: 0.125)) { _ in
      let said = on ? model.wrist.said : 0
      VStack(spacing: 4) {
        Line(model.words.clock(said), 40, .light, lines: 1).monospacedDigit().minimumScaleFactor(0.6).accessibilityLabel(model.words.spoken(said))
        if let cut {
          Line(model.words.cut(cut), 14, .medium, .amber, lines: 2).multilineTextAlignment(.center).frame(minHeight: 34)
        } else {
          Wave(levels: on ? model.wrist.levels : [], color: .green).frame(height: 34).padding(.horizontal, 14)
        }
      }
    }
  }
}

/// What became of a question, 77.
struct Reply: View {
  let model: Model
  let id: String
  @Environment(\.dynamicTypeSize) private var text
  @Environment(\.isLuminanceReduced) private var dim
  private var large: Bool { text.isAccessibilitySize }
  private var stands: Stands { model.shown?.stands ?? .leaves }

  var body: some View {
    // An answer is for its user: with the wrist down and nothing recorded, the system's hour is all that is left.
    Group { if dim { Color.clear } else { page } }
      .task(id: stands == .leaves) { if stands == .leaves { await model.missing(id) } }
      .top("")
  }

  private var page: some View {
    let (words, asked) = (model.words, model.shown?.asked)
    let answered = asked?.state == "done"
    return Paper(spacing: 5) {
      if let put = asked?.text {
        // Its user knows it: what became of it is what large words leave the room to.
        Line(put, 14, .regular, .soft, lines: large ? answered ? 1 : 2 : 3)
          .multilineTextAlignment(answered ? .leading : .center).frame(maxWidth: .infinity, alignment: answered ? .leading : .center)
      }
      if let asked, answered { answer(words, asked) } else { under(words, stands, asked) }
    } button: {
      if stands == .over, model.mayAsk {
        // Nothing was heard: said again.
        if asked?.state == "nothing", model.state.mic {
          Bottom(words: words["dictate"], icon: "mic") { model.startQuestion() }.disabled(model.busy)
        } else {
          Bottom(words: words["another"], quiet: true) { model.home(.ask) }
        }
      } else {
        Bottom(words: words["ok"], quiet: true) { model.home() }
      }
    }
  }

  /// Its first line in large: the answer itself.
  private func answer(_ words: Words, _ asked: Asked) -> some View {
    let lines = (asked.answer ?? "").split(separator: "\n", maxSplits: 1).map(String.init)
    return VStack(alignment: .leading, spacing: 5) {
      if let first = lines.first { Line(first, first.count > 70 ? 16 : 20, .semibold) }
      if lines.count > 1 { Line(lines[1]) }
      if let at = asked.at {
        let said = { (time: String) in asked.who.map { words.say("said_by", ["time": time, "name": $0]) } ?? words.say("said_at", ["time": time]) }
        HStack(spacing: 4) {
          Image(systemName: "clock").sized(12, .medium).accessibilityHidden(true)
          Line(said(words.clock(Double(at))), 13, .medium, .green).accessibilityLabel(said(words.spoken(Double(at))))
        }
        .foregroundStyle(Color.green)
      }
      if asked.more { Line(words["answer_more"], 13, .regular, .soft) }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
  }

  @ViewBuilder private func under(_ words: Words, _ stands: Stands, _ asked: Asked?) -> some View {
    switch stands {
    case .leaves:
      Journey(words: words)
      title(words["sending"])
    case .kept: waits("applewatch", words["question_kept"], words["note_kept_more"])
    case .full: waits("applewatch", words["question_kept"], words["phone_full"])
    case .away: waits("iphone", words["away"], words["answer_later"])
    case .writes: waits("waveform", words["question_writes"])
    case .waits(let by): waits("laptopcomputer", words.say("computer_away", ["name": by ?? words["computer"]]), words["leaves_later"])
    case .searches: waits("sparkles", words[large ? "searching" : "searches"])
    case .over: if asked?.state == "nothing" { waits("waveform", words["nothing_heard"]) } else { waits("exclamationmark", words["unanswered"], asked?.answer) }
    }
  }

  @ViewBuilder private func waits(_ icon: String, _ what: String, _ more: String? = nil) -> some View {
    // Under the question, it leaves the room for the words on a small watch.
    let under = model.shown?.asked?.text != nil
    if !under || !large { Seal(icon: icon, size: under ? 28 : 34) }
    title(what)
    if let more { Line(more, 13, .regular, .soft).multilineTextAlignment(.center) }
  }

  private func title(_ text: String) -> some View { Line(text, 15, .semibold).multilineTextAlignment(.center) }
}
