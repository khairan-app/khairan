// What the island and the lock screen are given of a recording. Compiled twice, in the app and in the extension that
// draws them (`gen/apple/Island`): the system matches the two by their name.

import ActivityKit
import Foundation

struct RecordingAttributes: ActivityAttributes {
  struct ContentState: Codable, Hashable {
    /// `recording`, `paused`, `closing` or `writing`.
    var stage: String
    var title: String
    var line: String
    /// Seconds recorded, for a clock that stands still.
    var recorded: Double
    /// When a recording without a pause would have started, for a clock that runs.
    var since: Date
    /// Of the text, 0 to 1.
    var share: Double?
    /// The last levels heard, 0 to 100.
    var bars: [Int]
    var mark: String
    var pause: String
    var resume: String
    var stop: String
    /// Said when the app no longer answers.
    var gone: String
    /// The one that has just come, for a moment.
    var answer: Answer?

    /// The answer to a question put from the phone or from the wrist.
    struct Answer: Codable, Hashable {
      var question: String
      /// Its beginning. The island alone shows it, on a phone that is not locked.
      var text: String
      /// When what it rests on was said, and by whom.
      var said: String?
      /// All that a locked screen says of it.
      var ready: String
      /// What a touch opens.
      var meeting: String
    }
  }
}
