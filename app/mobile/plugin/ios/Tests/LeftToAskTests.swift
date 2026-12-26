import Foundation
import Testing

@testable import Phone

/// The system may have ended the app: the touch then starts it again, and is left before anything can hear it.
@Suite(.serialized) struct LeftToAskTests {
  @Test func aButtonIsHeardOnceHoweverLateTheAppIsReady() {
    LeftToAsk.leave("resume")
    #expect(LeftToAsk.take() == "resume")
    #expect(LeftToAsk.take() == nil, "once")
    LeftToAsk.leave("resume", at: Date(timeIntervalSinceNow: -61))
    #expect(LeftToAsk.take() == nil, "the app did not start: nothing records the next day")
  }

  @Test func resumingWaitsForWhatTheMicrophoneAnswersToThisTouch() {
    LeftToAsk.answer(true)
    LeftToAsk.leave("resume")
    #expect(LeftToAsk.opened == nil, "the last answer is not this one")
    LeftToAsk.answer(false)
    #expect(LeftToAsk.opened == false)
    #expect(LeftToAsk.take() == "resume")
  }

  @Test func whatAWidgetOpensIsLeftApart() {
    LeftToOpen.leave("before", "event:e1")
    LeftToAsk.leave("stop")
    let open = LeftToOpen.take()
    #expect(open?.open == "before" && open?.id == "event:e1")
    #expect(LeftToOpen.take() == nil && LeftToAsk.take() == "stop")
  }
}
