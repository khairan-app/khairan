// What the faces of the watch draw. Apart from the other tests: SwiftUI has names of its own for `State` and `Link`.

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
