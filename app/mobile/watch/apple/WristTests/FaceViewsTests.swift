// What the faces and the pages of the watch draw. Apart from the other tests: SwiftUI has names of its own for `State` and `Link`.

import Foundation
import SwiftUI
import Testing

@testable import Wrist

/// Wrist down, what is sensitive is hidden by the system, for someone who asked it to.
@MainActor @Test func theLineOfTheFaceHidesTheTitleOfAMeeting() throws {
  let words = Words(try Data(contentsOf: URL(filePath: #filePath).appending(path: "../../../words/words.json").standardized), "fr")
  func drawn(_ title: String, _ redaction: RedactionReasons) throws -> Data {
    let meeting = Coming(key: "event:a", start: 1_800_000_600, end: 1_800_002_400, title: title)
    let line = NextLine(shown: OnFace(lang: "fr", meetings: [meeting]), moment: Moment(from: 1_800_000_000, to: meeting.start, meeting: meeting), words: words)
    let image = try #require(ImageRenderer(content: line.environment(\.redactionReasons, redaction)).cgImage)
    return try #require(image.dataProvider?.data as Data?)
  }
  // The same letters, so that a placeholder has the same size.
  #expect(try drawn("Point AVEC", []) != drawn("Point CAVE", []))
  #expect(try drawn("Point AVEC", .privacy) == drawn("Point CAVE", .privacy))
}

/// Whether anything of a page is drawn, the wrist up or down.
@MainActor func isDrawn(_ page: some View, dim: Bool) throws -> Bool {
  // Over black: where nothing is drawn, the image holds whatever was in its memory.
  func drawn(_ what: some View) throws -> Data {
    let image = try #require(ImageRenderer(content: what.frame(width: 162, height: 197).background(Color.black)).cgImage)
    return try #require(image.dataProvider?.data as Data?)
  }
  return try drawn(page.environment(\.isLuminanceReduced, dim)) != drawn(Color.clear)
}

/// A watch: its screen, and what watchOS keeps above and under a page, in points.
struct Size: CustomTestStringConvertible {
  let testDescription: String
  let (width, height, top, band): (Double, Double, Double, Double)

  init(_ name: String, _ width: Double, _ height: Double, top: Double, band: Double) {
    (testDescription, self.width, self.height, self.top, self.band) = (name, width, height, top, band)
  }
}

/// How far from the bottom of the screen of a watch a page ends.
@MainActor func left(under page: some View, on watch: Size, words: DynamicTypeSize) throws -> Double {
  let shown = page.safeAreaPadding(.top, watch.top).safeAreaPadding(.bottom, watch.band).safeAreaPadding(.horizontal, 2)
    .frame(width: watch.width, height: watch.height).background(Color.black).environment(\.colorScheme, .dark).environment(\.dynamicTypeSize, words)
  // A page that scrolls is the system's own view, which `ImageRenderer` does not draw.
  let view = NSHostingView(rootView: shown)
  view.frame = CGRect(x: 0, y: 0, width: watch.width, height: watch.height)
  view.layoutSubtreeIfNeeded()
  let drawn = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
  view.cacheDisplay(in: view.bounds, to: drawn)
  let last = (0..<drawn.pixelsHigh).last { row in
    stride(from: 0, to: drawn.pixelsWide, by: 2).contains { (drawn.colorAt(x: $0, y: row)?.usingColorSpace(.deviceRGB)?.greenComponent ?? 0) > 0.1 }
  }
  return Double(drawn.pixelsHigh - 1 - (try #require(last))) / (Double(drawn.pixelsHigh) / watch.height)
}
