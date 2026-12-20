import CoreGraphics
import XCTest
@testable import KhairanAudioKit

final class HotkeyMonitorTests: XCTestCase {
    func testKeyCodeMapping() {
        XCTAssertEqual(HotkeyMonitor.modifier(forKeyCode: 56), .shift)
        XCTAssertEqual(HotkeyMonitor.modifier(forKeyCode: 60), .shift)
        XCTAssertEqual(HotkeyMonitor.modifier(forKeyCode: 59), .ctrl)
        XCTAssertEqual(HotkeyMonitor.modifier(forKeyCode: 62), .ctrl)
        XCTAssertEqual(HotkeyMonitor.modifier(forKeyCode: 58), .alt)
        XCTAssertEqual(HotkeyMonitor.modifier(forKeyCode: 61), .alt)
        XCTAssertEqual(HotkeyMonitor.modifier(forKeyCode: 55), .cmd)
        XCTAssertEqual(HotkeyMonitor.modifier(forKeyCode: 54), .cmd)
        XCTAssertEqual(HotkeyMonitor.modifier(forKeyCode: 63), .fn)
        XCTAssertNil(HotkeyMonitor.modifier(forKeyCode: 0))
    }

    func testDownOrUpFromFlags() {
        XCTAssertTrue(HotkeyMonitor.isDown(keyCode: 58, flags: .maskAlternate))
        XCTAssertFalse(HotkeyMonitor.isDown(keyCode: 58, flags: []))
        XCTAssertTrue(HotkeyMonitor.isDown(keyCode: 56, flags: .maskShift))
        XCTAssertFalse(HotkeyMonitor.isDown(keyCode: 60, flags: .maskAlternate))
        XCTAssertTrue(HotkeyMonitor.isDown(keyCode: 59, flags: .maskControl))
        XCTAssertTrue(HotkeyMonitor.isDown(keyCode: 55, flags: .maskCommand))
        XCTAssertTrue(HotkeyMonitor.isDown(keyCode: 63, flags: .maskSecondaryFn))
        XCTAssertFalse(HotkeyMonitor.isDown(keyCode: 63, flags: []))
        // Not a modifier key code: never down.
        XCTAssertFalse(HotkeyMonitor.isDown(keyCode: 0, flags: .maskShift))
    }
}

extension HotkeyMonitorTests {
    func testSecureInputTurnsEveryEventIntoAnotherKey() {
        XCTAssertEqual(HotkeyMonitor.effectiveInput(.down(.shift), secureInput: true), .other)
        XCTAssertEqual(HotkeyMonitor.effectiveInput(.up(.shift), secureInput: true), .other)
        XCTAssertEqual(HotkeyMonitor.effectiveInput(.down(.shift), secureInput: false), .down(.shift))
        // Capitals typed in a password field (Shift, B, Shift, Shift, B...) never complete a pair.
        var matcher = HotkeyMatcher(bindings: [HotkeyBinding(id: "x", modifier: .shift, hold: false)])
        let events: [KeyInput] = [.down(.shift), .up(.shift), .down(.shift), .up(.shift)]
        var out: [(id: String, pressed: Bool)] = []
        for (i, e) in events.enumerated() {
            out += matcher.feed(HotkeyMonitor.effectiveInput(e, secureInput: true), atMs: UInt64(i * 50))
        }
        XCTAssertTrue(out.isEmpty)
    }

    func testNoTapWithoutAccessibility() {
        let monitor = HotkeyMonitor(isTrusted: { false }, isSecureInput: { false }, send: { _ in })
        monitor.update([HotkeyBinding(id: "x", modifier: .alt, hold: true)])
        let flushed = expectation(description: "main queue flushed")
        DispatchQueue.main.async {
            XCTAssertFalse(monitor.hasTap)
            monitor.retryIfNeeded()
            DispatchQueue.main.async {
                XCTAssertFalse(monitor.hasTap)
                flushed.fulfill()
            }
        }
        wait(for: [flushed], timeout: 2)
    }
}
