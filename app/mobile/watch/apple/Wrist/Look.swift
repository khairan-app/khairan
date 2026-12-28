// The colours and the shapes of the watch: black, light words, one green (`app/ui/src/mobile`, in the dark).

import SwiftUI

extension Color {
  init(_ hex: UInt32) { self.init(red: Double(hex >> 16 & 0xFF) / 255, green: Double(hex >> 8 & 0xFF) / 255, blue: Double(hex & 0xFF) / 255) }
  static let words = Color(0xF3F7F4)
  static let soft = Color(0xB4C2BB)
  static let card = Color(0x1C2320)
  static let raised = Color(0x2A332F)
  static let green = Color(0x84DAB6)
  static let amber = Color(0xFFBE55)
  static let live = Color(0xFF6A70)
  static let liveWords = Color(0xFF8187)
  static let dim = Color(0xA4B0AA)
}

extension ShapeStyle where Self == LinearGradient {
  static var main: LinearGradient { LinearGradient(colors: [Color(0x1F7A5C), Color(0x135842)], startPoint: .top, endPoint: .bottom) }
}

/// A size of the smallest watch, larger with the user's own.
private struct Sized: ViewModifier {
  @Environment(\.dynamicTypeSize) private var chosen
  let size: Double
  let weight: Font.Weight

  func body(content: Content) -> some View {
    let grows: Double =
      switch chosen {
      case .xSmall, .small, .medium, .large: 1
      case .xLarge: 1.06
      case .xxLarge: 1.12
      case .xxxLarge: 1.2
      case .accessibility1: 1.35
      default: 1.5
      }
    content.font(.system(size: size * grows, weight: weight))
  }
}

/// watchOS keeps a band under a page, for the round corners: nearly as high as the button on the latest watches. The button needs less
/// of it to be whole (measured on each watch, see the test), and is never closer to the bottom than to the sides.
private struct ToTheBottom: ViewModifier {
  func body(content: Content) -> some View {
    GeometryReader { page in
      // Without `minHeight`, a page that is too high while the band is still counted is given too little of it (SwiftUI, on a small watch).
      content.frame(maxWidth: .infinity, minHeight: 0, maxHeight: .infinity, alignment: .bottom)
        .padding(.bottom, max(6, page.safeAreaInsets.bottom - 23))
        .ignoresSafeArea(.container, edges: .bottom)
    }
  }
}

extension View {
  func sized(_ size: Double, _ weight: Font.Weight = .regular) -> some View { modifier(Sized(size: size, weight: weight)) }

  /// In the middle of a page that does not scroll: large words give way before the buttons do, and never under their usual size.
  func fitted() -> some View { multilineTextAlignment(.center).minimumScaleFactor(0.67) }

  /// A page whose button is at the bottom of the screen.
  func toTheBottom() -> some View { modifier(ToTheBottom()) }

  /// The name of the page, beside the time. The dot of a recording is not said.
  func top(_ title: String, _ color: Color = .green) -> some View {
    #if os(watchOS)
      navigationTitle { Text(title).foregroundStyle(color).accessibilityLabel(String(title.trimmingPrefix("● "))) }
    #else
      preference(key: Top.self, value: Top.Value(title: title, color: color))
    #endif
  }
}

#if !os(watchOS)
  /// What watchOS draws by itself.
  struct Top: PreferenceKey {
    struct Value: Equatable, Sendable {
      var title = ""
      var color = Color.green
    }
    static let defaultValue = Value()
    static func reduce(value: inout Value, nextValue: () -> Value) {
      let next = nextValue()
      if !next.title.isEmpty { value = next }
    }
  }
#endif

struct Line: View {
  let text: String
  var size = 15.0
  var weight = Font.Weight.regular
  var color = Color.words
  var lines: Int?

  init(_ text: String, _ size: Double = 15, _ weight: Font.Weight = .regular, _ color: Color = .words, lines: Int? = nil) {
    (self.text, self.size, self.weight, self.color, self.lines) = (text, size, weight, color, lines)
  }

  var body: some View { Text(text).sized(size, weight).foregroundStyle(color).lineLimit(lines) }
}

/// What the page is for.
struct Bottom: View {
  let words: String
  var icon: String?
  var quiet = false
  let touched: () -> Void
  @Environment(\.dynamicTypeSize) private var text

  var body: some View {
    Button(action: touched) {
      HStack(spacing: 6) {
        if let icon, !text.isAccessibilitySize { Image(systemName: icon).sized(15, .medium).accessibilityHidden(true) }
        Text(words).sized(16, .semibold).lineLimit(1).minimumScaleFactor(0.5)
      }
      .foregroundStyle(.white)
      .padding(.horizontal, 10)
      .frame(maxWidth: .infinity, minHeight: 44)
      .background(quiet ? AnyShapeStyle(Color.raised) : AnyShapeStyle(.main), in: .capsule)
      .contentShape(.capsule)
    }
    .buttonStyle(Pressed())
  }
}

/// No shape of the system's own under ours.
struct Pressed: ButtonStyle {
  @Environment(\.isEnabled) private var on

  func makeBody(configuration: Configuration) -> some View {
    configuration.label.opacity(on ? configuration.isPressed ? 0.7 : 1 : 0.5).scaleEffect(configuration.isPressed ? 0.97 : 1)
  }
}

/// A row of the home screen, or one that opens something.
struct Row<Content: View>: View {
  var chosen = false
  let touched: () -> Void
  @ViewBuilder let content: Content

  var body: some View {
    Button(action: touched) {
      content
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .padding(.horizontal, 12)
        .background(Color.card, in: .rect(cornerRadius: 20))
        .overlay { if chosen { RoundedRectangle(cornerRadius: 20).strokeBorder(Color.green, lineWidth: 1.5) } }
        .contentShape(.rect(cornerRadius: 20))
    }
    .buttonStyle(Pressed())
  }
}

struct Seal: View {
  let icon: String
  var size = 40.0

  var body: some View {
    Image(systemName: icon).font(.system(size: size * 0.46, weight: .medium)).foregroundStyle(Color.green)
      .frame(width: size, height: size).background(Color(0x17302A), in: .circle).accessibilityHidden(true)
  }
}

/// What the watch hears, on a line: the newest on the right.
struct Wave: View {
  let levels: [Float]
  let color: Color

  var body: some View {
    Canvas { context, size in
      let count = 30
      for i in 0..<count {
        let from = levels.count - count + i
        let level = CGFloat(from >= 0 ? levels[from] : 0.06)
        let (x, half) = (size.width * (CGFloat(i) + 0.5) / CGFloat(count), size.height / 2 * level)
        var line = Path()
        line.move(to: CGPoint(x: x, y: size.height / 2 - half))
        line.addLine(to: CGPoint(x: x, y: size.height / 2 + half))
        context.stroke(line, with: .color(color), style: StrokeStyle(lineWidth: 2.4, lineCap: .round))
      }
    }
    .accessibilityHidden(true)
  }
}
