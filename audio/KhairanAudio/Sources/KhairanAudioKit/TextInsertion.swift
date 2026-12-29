// « Dicter ici » (`insert_text`): puts a dictation where the cursor is, by typing it (synthesised
// keys) or, when the core asks, by pasting it through the clipboard.
//
// - The text goes to the app that was in front when the shortcut was released, and to no other:
//   the events are posted to that process.
// - Nothing goes into a protected field (secure keyboard entry, or a password field that says so).
// - Never a line break nor a tab: in a chat a return sends, in a terminal it runs a command.
// - The log holds an outcome and a count, never the text.
//
// What the system promises, and what it does not (CoreGraphics `CGEvent.h`):
// - `CGEventKeyboardSetUnicodeString` replaces the string of a keyboard event, but an app may
//   ignore it and translate the key code itself;
// - how many UTF-16 units an event may carry is not documented: 20 is what is known to pass;
// - `CGEventPostToPid` posts to one process: whether every app takes such keys is not said.
//
// Everything that touches the system is behind `InsertionSystem` and `InsertionClipboard`, so
// the tests post nothing and leave the clipboard alone.

import AppKit
import ApplicationServices
import Carbon.HIToolbox

/// The `mode` of `insert_text`.
enum InsertMode: String, Equatable {
    case type, paste
}

/// The `outcome` of `inserted`.
enum InsertOutcome: String, Equatable {
    case done, protected, moved, denied, partial, failed, unsupported
}

/// Where a dictation goes: what was in front when its shortcut was released.
struct InsertionTarget: Equatable {
    let pid: pid_t
    let protected: Bool
}

struct ClipboardEntry: Equatable {
    let type: String
    let data: Data
}

/// What the clipboard held: its items, each with its types in their order.
struct ClipboardContent: Equatable {
    let items: [[ClipboardEntry]]
}

@MainActor
protocol InsertionSystem: AnyObject, Sendable {
    /// The Accessibility permission.
    var isTrusted: Bool { get }
    /// Shift, Control, Option, Command or fn is physically down.
    var modifiersDown: Bool { get }
    func frontmostPid() -> pid_t?
    /// Secure keyboard entry is on, or the focused field is a password field.
    func isProtected() -> Bool
    func type(_ piece: [UInt16], to pid: pid_t)
    /// The key that gives « v » with ⌘ in the user's layout.
    func pasteKeyCode() -> UInt16?
    func pressPaste(_ keyCode: UInt16, to pid: pid_t)
    /// Seconds on a clock that only goes forward.
    func now() -> Double
    func pause(seconds: Double) async
}

@MainActor
protocol InsertionClipboard: AnyObject, Sendable {
    var changeCount: Int { get }
    /// An app asked for the text written last.
    var wasRead: Bool { get }
    /// nil: it cannot all be kept (too large, or unreadable).
    func save(limit: Int) -> ClipboardContent?
    /// Returns the change count of this write.
    func write(_ text: String) -> Int
    func restore(_ content: ClipboardContent)
}

enum TextPieces {
    /// UTF-16 units one event carries.
    static let units = 20

    /// `text` in pieces of at most `units`, cut between characters as the user sees them. Only a
    /// character longer than a piece is cut, between its scalars.
    static func cut(_ text: String) -> [[UInt16]] {
        var pieces: [[UInt16]] = []
        var piece: [UInt16] = []
        func add(_ next: [UInt16]) {
            if !piece.isEmpty, piece.count + next.count > units {
                pieces.append(piece)
                piece = []
            }
            piece += next
        }
        for character in text {
            let whole = Array(character.utf16)
            if whole.count <= units {
                add(whole)
            } else {
                character.unicodeScalars.forEach { add(Array($0.utf16)) }
            }
        }
        if !piece.isEmpty { pieces.append(piece) }
        return pieces
    }
}

@MainActor
final class TextInserter {
    /// As for `dictation_done`.
    static let maxBytes = 65_536
    static let pieceGap = 0.008
    static let modifierWait = 2.0
    /// A screenshot of a 5K screen is about 59 MB uncompressed: it is kept, and what is larger
    /// is not copied into memory twice for a few words (they are typed instead).
    static let clipboardLimit = 64 * 1024 * 1024
    /// How long an app has to read the clipboard after ⌘V.
    static let readWait = 5.0
    /// Kept after the first read: a clipboard manager may read before the app does.
    static let settle = 0.5

    private let system: InsertionSystem
    private let clipboard: InsertionClipboard

    nonisolated init(system: InsertionSystem, clipboard: InsertionClipboard) {
        self.system = system
        self.clipboard = clipboard
    }

    static func mac() -> TextInserter {
        TextInserter(system: MacInsertionSystem(), clipboard: PasteboardClipboard(.general))
    }

    /// What is in front now. A protected field counts even when no app is found.
    func target() -> InsertionTarget? {
        let protected = system.isProtected()
        guard let pid = system.frontmostPid() ?? (protected ? 0 : nil) else { return nil }
        return InsertionTarget(pid: pid, protected: protected)
    }

    func insert(_ text: String, mode: InsertMode, target: InsertionTarget?, cancel: CancelFlag) async -> InsertOutcome {
        guard Self.isInsertable(text) else { return .failed }
        if target?.protected == true { return .protected }
        // Without the permission the field cannot be asked: secure input still can.
        guard system.isTrusted else { return system.isProtected() ? .protected : .denied }
        guard let target, await modifiersReleased(cancel), !cancel.isCancelled else { return .failed }
        if let refusal = refusal(target) { return refusal }
        if mode == .paste, let key = system.pasteKeyCode(), let saved = clipboard.save(limit: Self.clipboardLimit) {
            return await paste(text, key: key, into: target, then: saved, cancel: cancel)
        }
        return await type(text, into: target, cancel: cancel)
    }

    /// Short enough, and no control character: U+2028 and U+2029 break a line too.
    private static func isInsertable(_ text: String) -> Bool {
        text.utf8.count <= maxBytes && !text.unicodeScalars.contains {
            switch $0.properties.generalCategory {
            case .control, .lineSeparator, .paragraphSeparator: return true
            default: return false
            }
        }
    }

    /// Why nothing more may go to `target` now.
    private func refusal(_ target: InsertionTarget) -> InsertOutcome? {
        if system.frontmostPid() != target.pid { return .moved }
        if system.isProtected() { return .protected }
        return nil
    }

    /// The keys of the shortcut are often still held: with them, a letter would be a command.
    private func modifiersReleased(_ cancel: CancelFlag) async -> Bool {
        let deadline = system.now() + Self.modifierWait
        while system.modifiersDown {
            if system.now() >= deadline || cancel.isCancelled { return false }
            await system.pause(seconds: 0.02)
        }
        return true
    }

    private func type(_ text: String, into target: InsertionTarget, cancel: CancelFlag) async -> InsertOutcome {
        for (index, piece) in TextPieces.cut(text).enumerated() {
            if index > 0 { await system.pause(seconds: Self.pieceGap) }
            if cancel.isCancelled { return index == 0 ? .failed : .partial }
            if let refusal = refusal(target) { return index == 0 ? refusal : .partial }
            system.type(piece, to: target.pid)
        }
        return .done
    }

    private func paste(_ text: String, key: UInt16, into target: InsertionTarget, then saved: ClipboardContent,
                       cancel: CancelFlag) async -> InsertOutcome
    {
        let written = clipboard.write(text)
        // What was copied meanwhile is the user's: it stays.
        defer {
            if clipboard.changeCount == written { clipboard.restore(saved) }
        }
        if cancel.isCancelled { return .failed }
        if let refusal = refusal(target) { return refusal }
        system.pressPaste(key, to: target.pid)
        let deadline = system.now() + Self.readWait
        while !clipboard.wasRead, !cancel.isCancelled, system.now() < deadline {
            await system.pause(seconds: 0.05)
        }
        guard clipboard.wasRead else { return .failed }
        await system.pause(seconds: Self.settle)
        return .done
    }
}

/// The text offered to the clipboard, given only when asked for: that is how a read is seen.
private final class PromisedText: NSObject, NSPasteboardItemDataProvider, @unchecked Sendable {
    private let text: String
    private let lock = NSLock()
    private var read = false

    init(_ text: String) {
        self.text = text
    }

    var wasRead: Bool { lock.withLock { read } }

    func pasteboard(_: NSPasteboard?, item: NSPasteboardItem, provideDataForType type: NSPasteboard.PasteboardType) {
        item.setString(text, forType: type)
        lock.withLock { read = true }
    }
}

@MainActor
final class PasteboardClipboard: InsertionClipboard {
    /// Clipboard managers leave aside what carries these (nspasteboard.org).
    private static let markers = ["org.nspasteboard.TransientType", "org.nspasteboard.ConcealedType"]

    private let pasteboard: NSPasteboard
    private var promised: PromisedText?

    private let mayRead: (NSPasteboard) -> Bool

    init(_ pasteboard: NSPasteboard, mayRead: @escaping (NSPasteboard) -> Bool = PasteboardClipboard.allowed) {
        self.pasteboard = pasteboard
        self.mayRead = mayRead
    }

    /// From macOS 15.4, the user may refuse an app the reading of the clipboard.
    nonisolated static func allowed(_ pasteboard: NSPasteboard) -> Bool {
        if #available(macOS 15.4, *) { return pasteboard.accessBehavior != .alwaysDeny }
        return true
    }

    var changeCount: Int { pasteboard.changeCount }
    var wasRead: Bool { promised?.wasRead ?? false }

    func save(limit: Int) -> ClipboardContent? {
        // nil, or nothing shown of a content that has types: unreadable, not empty.
        guard mayRead(pasteboard), let held = pasteboard.pasteboardItems,
              !held.isEmpty || (pasteboard.types ?? []).isEmpty
        else { return nil }
        var size = 0
        var items: [[ClipboardEntry]] = []
        for item in held {
            var entries: [ClipboardEntry] = []
            for type in item.types {
                guard let data = item.data(forType: type) else { return nil }
                size += data.count
                guard size <= limit else { return nil }
                entries.append(ClipboardEntry(type: type.rawValue, data: data))
            }
            items.append(entries)
        }
        return ClipboardContent(items: items)
    }

    func write(_ text: String) -> Int {
        let promised = PromisedText(text)
        let item = NSPasteboardItem()
        item.setDataProvider(promised, forTypes: [.string])
        for marker in Self.markers {
            item.setData(Data(), forType: NSPasteboard.PasteboardType(marker))
        }
        replace(with: [item])
        self.promised = promised
        return pasteboard.changeCount
    }

    func restore(_ content: ClipboardContent) {
        replace(with: content.items.map { entries in
            let item = NSPasteboardItem()
            for entry in entries {
                item.setData(entry.data, forType: NSPasteboard.PasteboardType(entry.type))
            }
            return item
        })
    }

    /// For this Mac only: the universal clipboard would send it to the user's other devices.
    private func replace(with items: [NSPasteboardItem]) {
        pasteboard.prepareForNewContents(with: .currentHostOnly)
        if !items.isEmpty { pasteboard.writeObjects(items) }
    }
}

/// The key that gives « v » with ⌘ held: it is not at the same place in every layout.
enum PasteKey {
    static func keyCode(translate: (UInt16) -> String?) -> UInt16? {
        (0 ..< 128).first { translate($0) == "v" }
    }

    /// What each key of `source` gives with ⌘ held; nil for a source without a layout.
    static func translation(of source: TISInputSource) -> ((UInt16) -> String?)? {
        guard let pointer = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) else { return nil }
        let layout = Unmanaged<CFData>.fromOpaque(pointer).takeUnretainedValue() as Data
        let keyboard = UInt32(LMGetKbdType())
        return { keyCode in
            layout.withUnsafeBytes { bytes -> String? in
                guard let start = bytes.bindMemory(to: UCKeyboardLayout.self).baseAddress else { return nil }
                var deadKeys: UInt32 = 0
                var length = 0
                var characters = [UniChar](repeating: 0, count: 4)
                let status = UCKeyTranslate(
                    start, keyCode, UInt16(kUCKeyActionDown), UInt32(cmdKey >> 8) & 0xFF, keyboard,
                    OptionBits(1 << kUCKeyTranslateNoDeadKeysBit), &deadKeys, characters.count, &length, &characters)
                guard status == noErr else { return nil }
                return String(decoding: characters.prefix(length), as: UTF16.self)
            }
        }
    }

    /// In the current layout, else in the Latin one macOS uses for shortcuts. Main thread only.
    @MainActor
    static func current() -> UInt16? {
        for source in [TISCopyCurrentKeyboardLayoutInputSource(), TISCopyCurrentASCIICapableKeyboardLayoutInputSource()] {
            if let source = source?.takeRetainedValue(), let translate = translation(of: source),
               let keyCode = keyCode(translate: translate)
            {
                return keyCode
            }
        }
        return nil
    }
}

/// The events of an insertion. A private source and flags set on every event: what the user holds
/// meanwhile is not added to them.
struct SyntheticKeys {
    /// Tells our events apart, so that `HotkeyMonitor` does not take them for a shortcut.
    static let mark: Int64 = 0x4B68_4169

    private let source = CGEventSource(stateID: .privateState)

    func typing(_ piece: [UInt16]) -> [CGEvent] {
        keys(0, flags: []).map { event in
            event.keyboardSetUnicodeString(stringLength: piece.count, unicodeString: piece)
            return event
        }
    }

    func paste(_ keyCode: UInt16) -> [CGEvent] {
        keys(keyCode, flags: .maskCommand)
    }

    /// A key going down then up.
    private func keys(_ keyCode: UInt16, flags: CGEventFlags) -> [CGEvent] {
        [true, false].compactMap { down in
            guard let event = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: down) else { return nil }
            event.flags = flags
            event.setIntegerValueField(.eventSourceUserData, value: Self.mark)
            return event
        }
    }
}

/// The real system. Main thread: AppKit, the keyboard layout and secure input are asked there.
@MainActor
final class MacInsertionSystem: InsertionSystem {
    private let keys = SyntheticKeys()
    private let systemWide = AXUIElementCreateSystemWide()

    init() {
        // An app that hangs must not hold the sidecar. Set on the system-wide element, this is the
        // timeout of the whole process: also of `CallMonitor`'s questions about elements that set
        // none of their own (its windows).
        AXUIElementSetMessagingTimeout(systemWide, 0.5)
    }

    var isTrusted: Bool { AXIsProcessTrusted() }

    var modifiersDown: Bool {
        !CGEventSource.flagsState(.hidSystemState)
            .intersection([.maskShift, .maskControl, .maskAlternate, .maskCommand, .maskSecondaryFn])
            .isEmpty
    }

    func frontmostPid() -> pid_t? {
        var pid: pid_t = 0
        if let app = focused(kAXFocusedApplicationAttribute), AXUIElementGetPid(app, &pid) == .success {
            return pid
        }
        return NSWorkspace.shared.frontmostApplication?.processIdentifier
    }

    func isProtected() -> Bool {
        if IsSecureEventInputEnabled() { return true }
        guard let element = focused(kAXFocusedUIElementAttribute) else { return false }
        var subrole: CFTypeRef?
        AXUIElementCopyAttributeValue(element, kAXSubroleAttribute as CFString, &subrole)
        return subrole as? String == kAXSecureTextFieldSubrole
    }

    func type(_ piece: [UInt16], to pid: pid_t) {
        keys.typing(piece).forEach { $0.postToPid(pid) }
    }

    func pasteKeyCode() -> UInt16? { PasteKey.current() }

    func pressPaste(_ keyCode: UInt16, to pid: pid_t) {
        keys.paste(keyCode).forEach { $0.postToPid(pid) }
    }

    func now() -> Double { ProcessInfo.processInfo.systemUptime }

    func pause(seconds: Double) async {
        try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000))
    }

    private func focused(_ attribute: String) -> AXUIElement? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(systemWide, attribute as CFString, &value) == .success,
              let value, CFGetTypeID(value) == AXUIElementGetTypeID()
        else { return nil }
        return (value as! AXUIElement)
    }
}
