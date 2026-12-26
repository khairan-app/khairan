import Foundation
import Testing

@testable import Phone

@Test func aLanguageIsGivenBackOnlyWhenThereIsNoRoomAndNoneThatIsNeeded() {
  let reserved = ["fr_FR", "de_DE", "es_ES", "it_IT", "en_US"].map { Locale(identifier: $0) }
  #expect(Languages.toRelease(Array(reserved.dropLast()), most: 5, kept: ["fr"]) == nil, "there is room")
  #expect(Languages.toRelease(reserved, most: 5, kept: ["fr", "pt"])?.identifier == "de_DE")
  #expect(Languages.toRelease(reserved, most: 5, kept: ["fr", "de", "es"])?.identifier == "it_IT")
  #expect(Languages.toRelease(reserved, most: 5, kept: ["fr", "de", "es", "it", "en"]) == nil, "all are needed")
}
