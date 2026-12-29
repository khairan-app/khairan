// « Dicter ici »: the insertion of a dictation. No test posts an event, and none reaches the
// user's clipboard: the system is a fake, and the real clipboard code works on a private
// pasteboard of its own.

import AppKit
import Carbon.HIToolbox
import CoreGraphics
import Foundation
import XCTest
@testable import KhairanAudioKit

@MainActor
final class FakeInsertionSystem: InsertionSystem {
    var isTrusted = true
    var front: pid_t? = 100
    var protected = false
    /// How many looks at the modifiers find one held.
    var heldLooks = 0
    var keyCode: UInt16? = 9
    var typed: [(piece: [UInt16], pid: pid_t)] = []
    var pasted: [(keyCode: UInt16, pid: pid_t)] = []
    var clock: Double = 0
    var pauses: [Double] = []
    var onType: (() -> Void)?
    var onPaste: (() -> Void)?
    var onPause: (() -> Void)?

    var modifiersDown: Bool {
        guard heldLooks > 0 else { return false }
        heldLooks -= 1
        return true
    }

    var text: String { String(decoding: typed.flatMap(\.piece), as: UTF16.self) }

    func frontmostPid() -> pid_t? { front }
    func isProtected() -> Bool { protected }
    func type(_ piece: [UInt16], to pid: pid_t) {
        typed.append((piece, pid))
        onType?()
    }
    func pasteKeyCode() -> UInt16? { keyCode }
    func pressPaste(_ keyCode: UInt16, to pid: pid_t) {
        pasted.append((keyCode, pid))
        onPaste?()
    }
    func now() -> Double { clock }
    func pause(seconds: Double) async {
        clock += seconds
        pauses.append(seconds)
        onPause?()
        await Task.yield()
    }
}

@MainActor
final class FakeClipboard: InsertionClipboard {
    var holds = "previous"
    var keepable = true
    var changeCount = 1
    var wasRead = false
    var writes: [String] = []
    var saves = 0
    var restores = 0

    func save(limit: Int) -> ClipboardContent? {
        saves += 1
        guard keepable else { return nil }
        return ClipboardContent(items: [[ClipboardEntry(type: "public.utf8-plain-text", data: Data(holds.utf8))]])
    }

    func write(_ text: String) -> Int {
        holds = text
        writes.append(text)
        wasRead = false
        changeCount += 1
        return changeCount
    }

    func restore(_ content: ClipboardContent) {
        restores += 1
        holds = content.items.first?.first.map { String(decoding: $0.data, as: UTF8.self) } ?? ""
        changeCount += 1
    }
}

private func decoded(_ pieces: [[UInt16]]) -> [String] {
    pieces.map { String(decoding: $0, as: UTF16.self) }
}

final class TextPiecesTests: XCTestCase {
    func testOneTwentyAndTwentyOneUnits() {
        XCTAssertEqual(decoded(TextPieces.cut("a")), ["a"])
        let twenty = String(repeating: "a", count: 20)
        XCTAssertEqual(decoded(TextPieces.cut(twenty)), [twenty])
        XCTAssertEqual(decoded(TextPieces.cut(twenty + "b")), [twenty, "b"])
        XCTAssertEqual(decoded(TextPieces.cut("")), [])
    }

    func testACharacterIsNeverCut() {
        let start = String(repeating: "a", count: 19)
        // Two units (emoji), four (flag), two (e followed by a combining accent).
        for character in ["👍", "🇫🇷", "e\u{301}"] {
            XCTAssertEqual(decoded(TextPieces.cut(start + character)), [start, character], character)
        }
    }

    func testACharacterLongerThanAPieceIsCutBetweenItsScalars() {
        let character = "a" + String(repeating: "\u{301}", count: 30)
        XCTAssertEqual(character.count, 1)
        let pieces = TextPieces.cut(character)
        XCTAssertEqual(pieces.map(\.count), [20, 11])
        XCTAssertEqual(decoded(pieces).joined().unicodeScalars.count, 31)
    }

    func testThePiecesMakeTheTextAgain() {
        let text = "Point « Cygne » à 9 h 👨‍👩‍👧 et 🇫🇷, déjà relu, puis on le renvoie à l’équipe."
        let pieces = TextPieces.cut(text)
        XCTAssertTrue(pieces.allSatisfy { !$0.isEmpty && $0.count <= 20 })
        XCTAssertEqual(decoded(pieces).joined(), text)
    }
}

@MainActor
final class TextInserterTests: XCTestCase {
    private let system = FakeInsertionSystem()
    private let clipboard = FakeClipboard()
    private let text = "Relire le devis Hublot demain matin, puis le renvoyer."

    private func insert(_ text: String? = nil, mode: InsertMode = .type,
                        target: InsertionTarget? = InsertionTarget(pid: 100, protected: false),
                        cancel: CancelFlag = CancelFlag()) async -> InsertOutcome
    {
        await TextInserter(system: system, clipboard: clipboard)
            .insert(text ?? self.text, mode: mode, target: target, cancel: cancel)
    }

    private func assertNothingSent(line: UInt = #line) {
        XCTAssertTrue(system.typed.isEmpty, "typed", line: line)
        XCTAssertTrue(system.pasted.isEmpty, "pasted", line: line)
        XCTAssertTrue(clipboard.writes.isEmpty, "clipboard written", line: line)
    }

    func testTypesTheTextInPiecesIntoTheAppOfTheRelease() async {
        let outcome = await insert()
        XCTAssertEqual(outcome, .done)
        XCTAssertEqual(system.text, text)
        XCTAssertGreaterThan(system.typed.count, 1)
        XCTAssertTrue(system.typed.allSatisfy { $0.pid == 100 && $0.piece.count <= 20 })
        XCTAssertEqual(system.pauses.count, system.typed.count - 1, "a pause between two pieces")
        XCTAssertEqual(clipboard.saves, 0)
    }

    func testNeverTypesALineBreakATabOrAnotherControlCharacter() async {
        for character in ["\n", "\r", "\r\n", "\t", "\u{1B}", "\u{7F}", "\u{85}", "\u{2028}", "\u{2029}"] {
            for mode in [InsertMode.type, .paste] {
                let outcome = await insert("avant\(character)après", mode: mode)
                XCTAssertEqual(outcome, .failed, "\(Array(character.unicodeScalars))")
            }
        }
        assertNothingSent()
    }

    func testAJoinedEmojiIsNotAControlCharacter() async {
        let outcome = await insert("👨‍👩‍👧")
        XCTAssertEqual(outcome, .done)
    }

    func testRefusesATextTooLongForADictation() async {
        let outcome = await insert(String(repeating: "a", count: 65_537))
        XCTAssertEqual(outcome, .failed)
        assertNothingSent()
    }

    func testNothingIsTypedIntoAProtectedField() async {
        let atRelease = await insert(target: InsertionTarget(pid: 100, protected: true))
        XCTAssertEqual(atRelease, .protected)
        system.protected = true
        let atInsertion = await insert()
        XCTAssertEqual(atInsertion, .protected)
        let pasting = await insert(mode: .paste)
        XCTAssertEqual(pasting, .protected)
        assertNothingSent()
        XCTAssertEqual(clipboard.saves, 0)
    }

    func testStopsWhenAProtectedFieldComesInTheMiddle() async {
        system.onType = { [system] in system.protected = true }
        let outcome = await insert()
        XCTAssertEqual(outcome, .partial)
        XCTAssertEqual(system.typed.count, 1)
    }

    func testNeverTypesIntoAnotherApp() async {
        system.front = 200
        let outcome = await insert()
        XCTAssertEqual(outcome, .moved)
        assertNothingSent()
    }

    func testStopsWhenTheAppChangesInTheMiddle() async {
        system.onType = { [system] in system.front = 200 }
        let outcome = await insert()
        XCTAssertEqual(outcome, .partial)
        XCTAssertEqual(system.typed.count, 1)
    }

    func testNeedsTheAccessibilityPermission() async {
        system.isTrusted = false
        let outcome = await insert()
        XCTAssertEqual(outcome, .denied)
        assertNothingSent()
    }

    func testFailsWithoutAnAppRememberedAtTheRelease() async {
        let outcome = await insert(target: nil)
        XCTAssertEqual(outcome, .failed)
        assertNothingSent()
    }

    func testWaitsForTheModifiersToBeReleased() async {
        system.heldLooks = 3
        system.onType = { [system] in XCTAssertEqual(system.heldLooks, 0) }
        let outcome = await insert()
        XCTAssertEqual(outcome, .done)
        XCTAssertEqual(system.text, text)
    }

    func testGivesUpWhenAModifierStaysDownForTwoSeconds() async {
        system.heldLooks = .max
        let outcome = await insert()
        XCTAssertEqual(outcome, .failed)
        assertNothingSent()
        XCTAssertEqual(system.clock, 2, accuracy: 0.1)
    }

    func testAnAppChangedWhileWaitingForTheModifiersGetsNothing() async {
        system.heldLooks = 2
        system.onPause = { [system] in system.front = 200 }
        let outcome = await insert()
        XCTAssertEqual(outcome, .moved)
        assertNothingSent()
    }

    func testACancelStopsTheTyping() async {
        let before = CancelFlag()
        before.cancel()
        let nothing = await insert(cancel: before)
        XCTAssertEqual(nothing, .failed)
        assertNothingSent()

        let during = CancelFlag()
        system.onType = { during.cancel() }
        let started = await insert(cancel: during)
        XCTAssertEqual(started, .partial)
        XCTAssertEqual(system.typed.count, 1)
    }

    func testPastesWithTheKeyOfTheLayoutAndPutsTheClipboardBack() async {
        system.keyCode = 47
        system.onPaste = { [clipboard] in clipboard.wasRead = true }
        let outcome = await insert(mode: .paste)
        XCTAssertEqual(outcome, .done)
        XCTAssertEqual(clipboard.writes, [text])
        XCTAssertEqual(system.pasted.map(\.keyCode), [47])
        XCTAssertEqual(system.pasted.map(\.pid), [100])
        XCTAssertEqual(clipboard.holds, "previous")
        XCTAssertTrue(system.typed.isEmpty)
    }

    func testWhatWasCopiedMeanwhileStaysInTheClipboard() async {
        system.onPaste = { [clipboard] in
            clipboard.wasRead = true
            clipboard.holds = "copied meanwhile"
            clipboard.changeCount += 1
        }
        let outcome = await insert(mode: .paste)
        XCTAssertEqual(outcome, .done)
        XCTAssertEqual(clipboard.holds, "copied meanwhile")
        XCTAssertEqual(clipboard.restores, 0)
    }

    func testAPasteNoAppReadsFailsAndPutsTheClipboardBack() async {
        let outcome = await insert(mode: .paste)
        XCTAssertEqual(outcome, .failed)
        XCTAssertEqual(clipboard.holds, "previous")
        XCTAssertGreaterThanOrEqual(system.clock, 5)
    }

    func testTypesWhenTheClipboardCannotBeKept() async {
        clipboard.keepable = false
        let outcome = await insert(mode: .paste)
        XCTAssertEqual(outcome, .done)
        XCTAssertEqual(system.text, text)
        XCTAssertTrue(clipboard.writes.isEmpty)
        XCTAssertTrue(system.pasted.isEmpty)
    }

    func testTypesWhenNoKeyOfTheLayoutGivesV() async {
        system.keyCode = nil
        let outcome = await insert(mode: .paste)
        XCTAssertEqual(outcome, .done)
        XCTAssertEqual(system.text, text)
        XCTAssertEqual(clipboard.saves, 0)
    }

    func testNoPasteIntoAnAppThatCameInFrontAfterTheCopy() async {
        // The clipboard is written, then the app changes before ⌘V.
        final class Switching: InsertionClipboard {
            let inner = FakeClipboard()
            var onWrite: (() -> Void)?
            var changeCount: Int { inner.changeCount }
            var wasRead: Bool { inner.wasRead }
            func save(limit: Int) -> ClipboardContent? { inner.save(limit: limit) }
            func write(_ text: String) -> Int {
                defer { onWrite?() }
                return inner.write(text)
            }
            func restore(_ content: ClipboardContent) { inner.restore(content) }
        }
        let switching = Switching()
        switching.onWrite = { [system] in system.front = 200 }
        let outcome = await TextInserter(system: system, clipboard: switching)
            .insert(text, mode: .paste, target: InsertionTarget(pid: 100, protected: false), cancel: CancelFlag())
        XCTAssertEqual(outcome, .moved)
        XCTAssertTrue(system.pasted.isEmpty)
        XCTAssertEqual(switching.inner.holds, "previous")
    }

    func testTheTargetIsTheAppInFrontAndItsProtection() async {
        let inserter = TextInserter(system: system, clipboard: clipboard)
        XCTAssertEqual(inserter.target(), InsertionTarget(pid: 100, protected: false))
        system.protected = true
        XCTAssertEqual(inserter.target(), InsertionTarget(pid: 100, protected: true))
        system.front = nil
        XCTAssertEqual(inserter.target(), InsertionTarget(pid: 0, protected: true), "protected, whatever is in front")
        system.protected = false
        XCTAssertNil(inserter.target())
    }
}

/// The real clipboard code, on a pasteboard that only this test knows.
@MainActor
final class PasteboardClipboardTests: XCTestCase {
    private var pasteboard: NSPasteboard!
    private var clipboard: PasteboardClipboard!
    private let custom = NSPasteboard.PasteboardType("org.example.custom")

    override func setUp() async throws {
        await MainActor.run {
            pasteboard = NSPasteboard.withUniqueName()
            clipboard = PasteboardClipboard(pasteboard)
        }
    }

    override func tearDown() async throws {
        await MainActor.run { pasteboard.releaseGlobally() }
    }

    private func copyTwoItems() {
        let first = NSPasteboardItem()
        first.setString("premier", forType: .string)
        first.setData(Data([1, 2, 3]), forType: custom)
        let second = NSPasteboardItem()
        second.setString("second", forType: .string)
        pasteboard.clearContents()
        pasteboard.writeObjects([first, second])
    }

    func testEveryItemAndTypeIsPutBack() throws {
        copyTwoItems()
        let saved = try XCTUnwrap(clipboard.save(limit: 1_000))
        _ = clipboard.write("dictée")
        clipboard.restore(saved)
        let items = try XCTUnwrap(pasteboard.pasteboardItems)
        XCTAssertEqual(items.map { $0.string(forType: .string) }, ["premier", "second"])
        XCTAssertEqual(items.first?.data(forType: custom), Data([1, 2, 3]))
    }

    func testAContentAboveTheLimitIsNotKept() {
        copyTwoItems()
        // 7 + 3 + 6 bytes.
        XCTAssertNotNil(clipboard.save(limit: 16))
        XCTAssertNil(clipboard.save(limit: 15))
    }

    func testAClipboardMacOSRefusesToShowIsNotKept() {
        copyTwoItems()
        // Kept as empty, it would be « put back » over what the user copied.
        XCTAssertNil(PasteboardClipboard(pasteboard, mayRead: { _ in false }).save(limit: 1_000))
    }

    func testAnEmptyClipboardIsEmptiedAgain() throws {
        pasteboard.clearContents()
        let saved = try XCTUnwrap(clipboard.save(limit: 1_000))
        _ = clipboard.write("dictée")
        clipboard.restore(saved)
        XCTAssertEqual(pasteboard.pasteboardItems?.count ?? 0, 0)
    }

    func testTheTextIsMarkedAndItsReadingIsSeen() {
        let count = clipboard.write("dictée")
        XCTAssertEqual(count, clipboard.changeCount)
        let types = pasteboard.types ?? []
        XCTAssertTrue(types.contains(NSPasteboard.PasteboardType("org.nspasteboard.TransientType")))
        XCTAssertTrue(types.contains(NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType")))
        XCTAssertFalse(clipboard.wasRead, "listing the types reads nothing")
        XCTAssertEqual(pasteboard.string(forType: .string), "dictée")
        XCTAssertTrue(clipboard.wasRead)
        _ = clipboard.write("autre")
        XCTAssertFalse(clipboard.wasRead)
    }
}

@MainActor
final class PasteKeyTests: XCTestCase {
    func testTheFirstKeyThatGivesVIsTheOne() {
        XCTAssertEqual(PasteKey.keyCode(translate: { $0 == 47 || $0 == 60 ? "v" : "a" }), 47)
        XCTAssertNil(PasteKey.keyCode(translate: { _ in "м" }))
        XCTAssertNil(PasteKey.keyCode(translate: { _ in nil }))
    }

    /// The layouts macOS ships: reading them types nothing.
    private func keyCode(inLayout name: String) throws -> UInt16? {
        let filter = [kTISPropertyInputSourceID as String: "com.apple.keylayout.\(name)"] as CFDictionary
        let sources = TISCreateInputSourceList(filter, true)?.takeRetainedValue() as? [TISInputSource]
        let source = try XCTUnwrap(sources?.first, name)
        return PasteKey.keyCode(translate: try XCTUnwrap(PasteKey.translation(of: source), name))
    }

    func testEachLayoutHasItsOwnKey() throws {
        XCTAssertEqual(try keyCode(inLayout: "US"), 9)
        XCTAssertEqual(try keyCode(inLayout: "French"), 9)
        // Dvorak has its « v » where QWERTY has « . ».
        XCTAssertEqual(try keyCode(inLayout: "Dvorak"), 47)
        // With ⌘ held, this one is QWERTY again.
        XCTAssertEqual(try keyCode(inLayout: "DVORAK-QWERTYCMD"), 9)
    }
}

/// The events are made and looked at, never posted.
final class SyntheticKeysTests: XCTestCase {
    func testTypedEventsCarryTheTextNoModifierAndOurMark() throws {
        let piece = Array("é 👍".utf16)
        let events = SyntheticKeys().typing(piece)
        XCTAssertEqual(events.map(\.type), [.keyDown, .keyUp])
        for event in events {
            XCTAssertEqual(event.flags.intersection([.maskShift, .maskControl, .maskAlternate, .maskCommand, .maskSecondaryFn]), [])
            XCTAssertEqual(event.getIntegerValueField(.eventSourceUserData), SyntheticKeys.mark)
            var length = 0
            var units = [UniChar](repeating: 0, count: 40)
            event.keyboardGetUnicodeString(maxStringLength: 40, actualStringLength: &length, unicodeString: &units)
            XCTAssertEqual(Array(units.prefix(length)), piece)
        }
    }

    func testPasteEventsHoldCommandOnly() {
        let events = SyntheticKeys().paste(47)
        XCTAssertEqual(events.map(\.type), [.keyDown, .keyUp])
        for event in events {
            XCTAssertEqual(event.getIntegerValueField(.keyboardEventKeycode), 47)
            XCTAssertEqual(event.flags.intersection([.maskShift, .maskControl, .maskAlternate, .maskCommand]), .maskCommand)
            XCTAssertEqual(event.getIntegerValueField(.eventSourceUserData), SyntheticKeys.mark)
        }
    }
}
