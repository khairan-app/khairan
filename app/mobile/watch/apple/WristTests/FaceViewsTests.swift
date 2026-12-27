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
