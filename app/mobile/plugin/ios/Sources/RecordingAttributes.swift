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
  }
}

/// A button touched there: the name of the notification the app hears, its object being `mark`, `pause`, `resume` or `stop`.
let recordingAsked = Notification.Name("app.khairan.recording.asked")
