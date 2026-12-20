import Foundation
import XCTest
@testable import KhairanAudioKit

/// `fixtures/protocol/hotkey-sequences.json` is shared with the Rust matcher
/// (`crates/khairan-audio-common/src/hotkeys.rs`): both must produce the same events.
final class HotkeyMatcherTests: XCTestCase {
    private func fixtureCases() throws -> [[String: Any]] {
        // audio/KhairanAudio/Tests/KhairanAudioTests/HotkeyMatcherTests.swift → repository root.
        var root = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { root.deleteLastPathComponent() }
        let url = root.appendingPathComponent("fixtures/protocol/hotkey-sequences.json")
        let data = try Data(contentsOf: url)
        return try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [[String: Any]])
    }

    private func modifier(_ name: Any?, _ caseName: String) throws -> HotkeyModifier {
        try XCTUnwrap((name as? String).flatMap { HotkeyModifier(name: $0) }, "\(caseName): unknown modifier \(String(describing: name))")
    }

    func testSequencesMatchTheSharedFixture() throws {
        let cases = try fixtureCases()
        XCTAssertGreaterThanOrEqual(cases.count, 15)
        for c in cases {
            let name = c["name"] as? String ?? "?"
            let bindings = try (c["bindings"] as? [[String: Any]] ?? []).map { b in
                try XCTUnwrap(
                    HotkeyBinding(id: b["id"] as? String ?? "", keys: b["keys"] as? String ?? "", hold: b["hold"] as? Bool ?? false),
                    "\(name): bad binding \(b)")
            }
            var matcher = HotkeyMatcher(bindings: bindings)
            var got: [String] = []
            for input in c["inputs"] as? [[String: Any]] ?? [] {
                let at = UInt64(try XCTUnwrap(input["t"] as? Int, "\(name): bad time"))
                let key: KeyInput
                if let m = input["down"] {
                    key = .down(try modifier(m, name))
                } else if let m = input["up"] {
                    key = .up(try modifier(m, name))
                } else {
                    XCTAssertEqual(input["other"] as? Bool, true, "\(name): bad input \(input)")
                    key = .other
                }
                for e in matcher.feed(key, atMs: at) {
                    got.append("\(at) \(e.id) \(e.pressed ? "pressed" : "released")")
                }
            }
            let want = (c["expect"] as? [[String: Any]] ?? []).map {
                "\($0["t"] as? Int ?? -1) \($0["id"] as? String ?? "") \($0["state"] as? String ?? "")"
            }
            XCTAssertEqual(got, want, "case \(name)")
        }
    }

    func testReleaseAllEndsAHeldHotkey() throws {
        let binding = try XCTUnwrap(HotkeyBinding(id: "aside", keys: "Alt+Alt", hold: true))
        var m = HotkeyMatcher(bindings: [binding])
        _ = m.feed(.down(.alt), atMs: 0)
        _ = m.feed(.up(.alt), atMs: 50)
        XCTAssertEqual(m.feed(.down(.alt), atMs: 100).map { "\($0.id) \($0.pressed)" }, ["aside true"])
        XCTAssertEqual(m.releaseAll().map { "\($0.id) \($0.pressed)" }, ["aside false"])
        XCTAssertTrue(m.releaseAll().isEmpty)
        XCTAssertTrue(m.feed(.up(.alt), atMs: 200).isEmpty)
    }
}
