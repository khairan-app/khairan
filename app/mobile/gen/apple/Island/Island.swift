// All that Khairan draws outside its own screen.

import SwiftUI
import WidgetKit

@main
struct Island: WidgetBundle {
  var body: some Widget {
    NextMeeting()
    ToDo()
    NewNote()
    Record()
    RecordingIsland()
    RecordControl()
    NoteControl()
  }
}
