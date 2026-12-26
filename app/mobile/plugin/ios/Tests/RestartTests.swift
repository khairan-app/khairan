import Foundation
import KhairanCatcher
import Testing

@testable import Phone

/// An engine that starts once it was asked `failures` times before, and a clock that runs what waits when told to.
private final class FakeEngine: @unchecked Sendable {
  var failures: Int
  var tries = 0
  var gaveUp = 0
  var waits: [TimeInterval] = []
  private var waiting: [() -> Void] = []
  private(set) lazy var restart = Restart { [unowned self] wait, then in
    waits.append(wait)
    waiting.append(then)
  }

  init(failures: Int) { self.failures = failures }

  func changed() {
    restart.begin(
      { [unowned self] in
        tries += 1
        return tries > failures
      }, gaveUp: { [unowned self] in gaveUp += 1 })
  }

  func passes() {
    while !waiting.isEmpty { waiting.removeFirst()() }
  }
}

struct RestartTests {
  @Test func startsAtOnceWithoutWaiting() {
    let engine = FakeEngine(failures: 0)
    engine.changed()
    #expect(engine.tries == 1)
    #expect(engine.waits == [])
  }

  @Test func triesAgainAMomentLaterUntilItStarts() {
    let engine = FakeEngine(failures: 2)
    engine.changed()
    engine.passes()
    #expect(engine.tries == 3)
    #expect(engine.waits == [0.3, 1])
    #expect(engine.gaveUp == 0)
  }

  @Test func givesUpOnceAfterFourTries() {
    let engine = FakeEngine(failures: .max)
    engine.changed()
    engine.passes()
    #expect(engine.tries == 4)
    #expect(engine.waits == [0.3, 1, 2])
    #expect(engine.gaveUp == 1)
  }

  /// A new engine that fails may say itself that the sound changed: counted from the start again, it would never end.
  @Test func aChangeWhileItTriesDoesNotStartTheCountAgain() {
    let engine = FakeEngine(failures: .max)
    engine.changed()
    engine.changed()
    engine.passes()
    #expect(engine.tries == 4)
    #expect(engine.gaveUp == 1)
  }

  @Test func nothingIsTriedOnceCancelled() {
    let engine = FakeEngine(failures: .max)
    engine.changed()
    engine.restart.cancel()
    engine.passes()
    #expect(engine.tries == 1)
    #expect(engine.gaveUp == 0)
  }

  @Test func aLaterChangeHasItsOwnTries() {
    let engine = FakeEngine(failures: 1)
    engine.changed()
    engine.passes()
    engine.failures = 3
    engine.changed()
    engine.passes()
    #expect(engine.tries == 4)
    #expect(engine.waits == [0.3, 0.3])
    #expect(engine.gaveUp == 0)
  }
}

struct GuardedTests {
  @Test func anExceptionOfTheSystemBecomesAnError() {
    #expect(throws: (any Error).self) {
      try guarded { NSException(name: .internalInconsistencyException, reason: "the format changed").raise() }
    }
  }

  @Test func whatTheCallGivesOrThrowsGoesThrough() throws {
    #expect(try guarded { 3 } == 3)
    #expect(throws: CocoaError.self) { try guarded { throw CocoaError(.featureUnsupported) } }
  }
}
