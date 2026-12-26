// Which language an app gives back to iOS: it may keep only a few for its text, and what needs one more fails from then on.

import Foundation

enum Languages {
  /// The first of the languages `reserved` that is none of `kept` (ISO codes), once there are `most` of them.
  static func toRelease(_ reserved: [Locale], most: Int, kept: [String]) -> Locale? {
    guard reserved.count >= most else { return nil }
    return reserved.first { !kept.contains($0.language.languageCode?.identifier ?? "") }
  }
}
