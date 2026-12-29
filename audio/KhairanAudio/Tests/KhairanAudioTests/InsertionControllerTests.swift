// « Dicter ici » in the command loop: the app of the release, and one answer per `insert_text`.
// The system is the fake of `TextInsertionTests`: nothing is posted.

import Foundation
import XCTest
@testable import KhairanAudioKit

private final class SilentStream: DictationStream, @unchecked Sendable {
    func stop() -> [Float] { [] }
    func cancel() {}
}

private final class Sent: @unchecked Sendable {
    private let lock = NSLock()
    private var messages: [[String: Any]] = []

    lazy var output = Output(writer: { [weak self] data in
        if let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            self?.lock.lock()
            self?.messages.append(object)
            self?.lock.unlock()
        }
        return true
    })

    private func all() -> [[String: Any]] { lock.withLock { messages } }

    /// The outcomes answered for `id`, once there are `count` of them.
    func outcomes(_ id: String, count: Int = 1) async -> [String] {
        let outcomes = { self.all().filter { $0["type"] as? String == "inserted" && $0["id"] as? String == id }
            .compactMap { $0["outcome"] as? String } }
        let deadline = Date().addingTimeInterval(5)
        while outcomes().count < count, Date() < deadline {
            try? await Task.sleep(nanoseconds: 10_000_000)
        }
        return outcomes()
    }

    func wait(for type: String) async {
        let deadline = Date().addingTimeInterval(5)
        while !all().contains(where: { $0["type"] as? String == type }), Date() < deadline {
            try? await Task.sleep(nanoseconds: 10_000_000)
        }
    }
}

final class InsertionControllerTests: XCTestCase {
    @MainActor
    private func makeController(_ system: FakeInsertionSystem, _ sent: Sent) -> Controller {
        let inserter = TextInserter(system: system, clipboard: FakeClipboard())
        return Controller(
            output: sent.output,
            microphone: MicrophoneAuthorization(status: { .granted }, request: { .granted }),
            makeDictationStream: { _, _ in SilentStream() },
            makeInserter: { inserter }
        )
    }

    /// A dictation recorded and released, its text sent back to the core.
    private func dictate(_ controller: Controller, _ sent: Sent, id: String, insert: Bool = true) async {
        await controller.handle(.dictateStart(id: id, insert: insert))
        await controller.handle(.dictateStop(id: id))
        await sent.wait(for: "dictation_done")
    }

    @MainActor
    func testInsertsIntoTheAppOfTheRelease() async {
        let system = FakeInsertionSystem()
        let sent = Sent()
        let controller = makeController(system, sent)
        await dictate(controller, sent, id: "d-1")
        await controller.handle(.insertText(id: "d-1", text: "Relire le devis.", mode: .type))
        let outcomes = await sent.outcomes("d-1")
        XCTAssertEqual(outcomes, ["done"])
        XCTAssertEqual(system.text, "Relire le devis.")
        XCTAssertEqual(system.typed.first?.pid, 100)
    }

    @MainActor
    func testTheAppThatCameInFrontAfterTheReleaseGetsNothing() async {
        let system = FakeInsertionSystem()
        let sent = Sent()
        let controller = makeController(system, sent)
        await dictate(controller, sent, id: "d-1")
        system.front = 200
        await controller.handle(.insertText(id: "d-1", text: "Relire le devis.", mode: .type))
        let outcomes = await sent.outcomes("d-1")
        XCTAssertEqual(outcomes, ["moved"])
        XCTAssertTrue(system.typed.isEmpty)
    }

    @MainActor
    func testAFieldProtectedAtTheReleaseGetsNothingLater() async {
        let system = FakeInsertionSystem()
        system.protected = true
        let sent = Sent()
        let controller = makeController(system, sent)
        await dictate(controller, sent, id: "d-1")
        system.protected = false
        await controller.handle(.insertText(id: "d-1", text: "Relire le devis.", mode: .type))
        let outcomes = await sent.outcomes("d-1")
        XCTAssertEqual(outcomes, ["protected"])
        XCTAssertTrue(system.typed.isEmpty)
    }

    @MainActor
    func testEveryInsertTextIsAnsweredAndAReleaseServesOnce() async {
        let system = FakeInsertionSystem()
        let sent = Sent()
        let controller = makeController(system, sent)
        // Never dictated, not a dictation for the cursor, then an unknown mode.
        await controller.handle(.insertText(id: "d-9", text: "Rien.", mode: .type))
        await dictate(controller, sent, id: "d-1", insert: false)
        await controller.handle(.insertText(id: "d-1", text: "Rien.", mode: .type))
        await dictate(controller, sent, id: "d-2")
        await controller.handle(.insertText(id: "d-2", text: "Rien.", mode: nil))
        for id in ["d-9", "d-1", "d-2"] {
            let outcomes = await sent.outcomes(id)
            XCTAssertEqual(outcomes, ["failed"], id)
        }
        XCTAssertTrue(system.typed.isEmpty)

        await dictate(controller, sent, id: "d-3")
        await controller.handle(.insertText(id: "d-3", text: "Une fois.", mode: .type))
        _ = await sent.outcomes("d-3")
        await controller.handle(.insertText(id: "d-3", text: "Deux fois.", mode: .type))
        let outcomes = await sent.outcomes("d-3", count: 2)
        XCTAssertEqual(outcomes, ["done", "failed"])
        XCTAssertEqual(system.text, "Une fois.")
    }

    @MainActor
    func testDictateCancelStopsTheTyping() async {
        let system = FakeInsertionSystem()
        let sent = Sent()
        let controller = makeController(system, sent)
        await dictate(controller, sent, id: "d-1")
        // The command loop stays free during the insertion: the cancel arrives in the middle.
        var cancelled = false
        system.onPause = {
            guard !cancelled else { return }
            cancelled = true
            Task { await controller.handle(.dictateCancel(id: "d-1")) }
        }
        let text = String(repeating: "Relire le devis. ", count: 2_000)
        await controller.handle(.insertText(id: "d-1", text: text, mode: .type))
        let outcomes = await sent.outcomes("d-1")
        XCTAssertEqual(outcomes, ["partial"])
        XCTAssertLessThan(system.text.utf16.count, text.utf16.count)
    }
}
