import Foundation

/// A key event fed to the `HotkeyMatcher`.
enum KeyInput: Equatable {
    /// A modifier went down (auto-repeat included).
    case down(HotkeyModifier)
    /// A modifier went up.
    case up(HotkeyModifier)
    /// Any non-modifier key went down.
    case other
}

/// Decides when a sequence of key events is a double press of one modifier. Pure: no clock, no
/// I/O; the time of each event comes in as `atMs`. The same rules, line for line, are in the
/// Rust matcher (`crates/khairan-audio-common/src/hotkeys.rs`), and both are tested on
/// `fixtures/protocol/hotkey-sequences.json`.
struct HotkeyMatcher {
    /// Two presses count when the second comes within this many milliseconds of the first press.
    static let doublePressMs: UInt64 = 400

    private let bindings: [HotkeyBinding]
    private var down: [HotkeyModifier] = []
    /// Since `down` was last empty, one modifier went down and no other key.
    private var clean = false
    /// The current lone press and its time.
    private var pending: (modifier: HotkeyModifier, at: UInt64)?
    /// The last finished clean tap, timed from its press.
    private var lastTap: (modifier: HotkeyModifier, at: UInt64)?
    /// Indexes into `bindings` of the hold bindings that are active.
    private var active: [Int] = []

    init(bindings: [HotkeyBinding]) {
        self.bindings = bindings
    }

    /// Feeds one key event; returns the (id, pressed) events it produces, in order.
    mutating func feed(_ input: KeyInput, atMs: UInt64) -> [(id: String, pressed: Bool)] {
        var out: [(id: String, pressed: Bool)] = []
        switch input {
        case .down(let m):
            if down.contains(m) { return out }
            if down.isEmpty {
                down.append(m)
                clean = true
                if let tap = lastTap, tap.modifier == m, (atMs >= tap.at ? atMs - tap.at : 0) <= Self.doublePressMs {
                    fire(m, &out)
                    lastTap = nil
                    pending = nil
                    clean = false
                } else {
                    pending = (m, atMs)
                }
            } else {
                down.append(m)
                clean = false
                pending = nil
                lastTap = nil
                releaseActive(nil, &out)
            }
        case .up(let m):
            guard let index = down.firstIndex(of: m) else { return out }
            down.remove(at: index)
            releaseActive(m, &out)
            if let p = pending, down.isEmpty, clean, p.modifier == m {
                lastTap = p
                pending = nil
            } else {
                pending = nil
            }
        case .other:
            clean = false
            pending = nil
            lastTap = nil
            releaseActive(nil, &out)
        }
        return out
    }

    /// Ends every hold hotkey still active and forgets all state (the sidecar stops or restarts).
    mutating func releaseAll() -> [(id: String, pressed: Bool)] {
        var out: [(id: String, pressed: Bool)] = []
        releaseActive(nil, &out)
        down.removeAll()
        clean = false
        pending = nil
        lastTap = nil
        return out
    }

    private mutating func fire(_ m: HotkeyModifier, _ out: inout [(id: String, pressed: Bool)]) {
        for (i, b) in bindings.enumerated() where b.modifier == m {
            out.append((b.id, true))
            if b.hold {
                active.append(i)
            } else {
                out.append((b.id, false))
            }
        }
    }

    /// Releases the active holds bound to `only`, or all of them when it is nil.
    private mutating func releaseActive(_ only: HotkeyModifier?, _ out: inout [(id: String, pressed: Bool)]) {
        active.removeAll { i in
            guard only == nil || bindings[i].modifier == only else { return false }
            out.append((bindings[i].id, false))
            return true
        }
    }
}
