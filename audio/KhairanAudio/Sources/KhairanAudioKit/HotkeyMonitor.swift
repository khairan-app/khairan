// Watches the keyboard for double-press shortcuts (`hotkeys` command) with a listen-only
// CGEvent tap, and feeds `HotkeyMatcher`.
//
// - The tap is listen-only: the callback returns the event unchanged, so no key is swallowed.
//   The keys that `TextInsertion` types carry a mark and are left aside.
// - It needs the Accessibility permission (no entitlement). Without it `CGEvent.tapCreate`
//   returns nil: the monitor logs it and tries again on the next `hotkeys` or `permissions`
//   command. `tapCreate` is only called when the process is Accessibility-trusted: a listen-only
//   keyboard tap is governed by Input Monitoring, and calling it untrusted could raise that
//   prompt, which Khairan never asks for and which does not match the UI's Accessibility hint.
// - Secure keyboard entry (password fields): macOS stops delivering keyDown but still delivers
//   flagsChanged, so typing capitals would look like a double Shift. While secure input is on,
//   every event is fed to the matcher as `.other`, so no pair can complete.
// - Privacy: only modifier changes and "some other key went down" reach the matcher. Key codes
//   of regular keys and characters are never read, stored, logged or sent. The log never holds
//   more than `hotkey <id> pressed`.
// - Threading: the tap sits on the main run loop, so its callback, the matcher and the tap's
//   state all live on the main thread. The public methods may be called from any thread
//   (the `Controller` actor calls them): they hop to the main queue first.

import ApplicationServices
import Carbon.HIToolbox
import CoreGraphics
import Foundation

final class HotkeyMonitor {
    private let send: (OutgoingMessage) -> Void
    private var bindings: [HotkeyBinding] = []
    private var matcher = HotkeyMatcher(bindings: [])
    private var tap: CFMachPort?
    private var source: CFRunLoopSource?
    /// The missing-permission warning was already logged since the last `update`.
    private var unavailableLogged = false

    private let isTrusted: () -> Bool
    private let isSecureInput: () -> Bool

    /// The monitor lives as long as the process (the `Controller` owns it): there is no `deinit`,
    /// so the tap, which holds an unretained pointer to `self`, can never outlive it.
    init(isTrusted: @escaping () -> Bool = { AXIsProcessTrusted() },
         isSecureInput: @escaping () -> Bool = { IsSecureEventInputEnabled() },
         send: @escaping (OutgoingMessage) -> Void)
    {
        self.isTrusted = isTrusted
        self.isSecureInput = isSecureInput
        self.send = send
    }

    /// Whether a live tap exists (main thread only; for tests).
    var hasTap: Bool { tap != nil }

    /// The input the matcher gets: while secure input is on, every event counts as another key.
    static func effectiveInput(_ input: KeyInput, secureInput: Bool) -> KeyInput {
        secureInput ? .other : input
    }

    /// Replaces the watched bindings: ends any held hotkey, then creates, keeps or removes the tap.
    func update(_ bindings: [HotkeyBinding]) {
        onMain { [self] in
            emit(matcher.releaseAll())
            self.bindings = bindings
            matcher = HotkeyMatcher(bindings: bindings)
            unavailableLogged = false
            reconcileTap()
        }
    }

    /// Creates the tap again when bindings exist but there is no live tap (the Accessibility
    /// permission was missing, or was revoked and granted again); does nothing when the tap is
    /// healthy. Called when permissions are re-checked.
    func retryIfNeeded() {
        onMain { [self] in
            if !bindings.isEmpty { reconcileTap() }
        }
    }

    // MARK: - Pure helpers

    /// The modifier of a `flagsChanged` key code (left and right sides map to the same one).
    static func modifier(forKeyCode keyCode: Int64) -> HotkeyModifier? {
        switch keyCode {
        case 56, 60: return .shift
        case 59, 62: return .ctrl
        case 58, 61: return .alt
        case 55, 54: return .cmd
        case 63: return .fn
        default: return nil
        }
    }

    /// Whether the modifier of `keyCode` is down according to `flags`. The flag stays set while
    /// either side is down, so a modifier is up only when its flag clears (left and right sides
    /// are the same modifier).
    static func isDown(keyCode: Int64, flags: CGEventFlags) -> Bool {
        guard let m = modifier(forKeyCode: keyCode) else { return false }
        switch m {
        case .shift: return flags.contains(.maskShift)
        case .ctrl: return flags.contains(.maskControl)
        case .alt: return flags.contains(.maskAlternate)
        case .cmd: return flags.contains(.maskCommand)
        case .fn: return flags.contains(.maskSecondaryFn)
        }
    }

    // MARK: - Tap (main thread only)

    private func onMain(_ work: @escaping () -> Void) {
        DispatchQueue.main.async(execute: work)
    }

    private func reconcileTap() {
        if bindings.isEmpty {
            removeTap()
            return
        }
        if let port = tap {
            if CFMachPortIsValid(port), CGEvent.tapIsEnabled(tap: port) { return }
            // A dead tap (permission revoked, then granted again) is never revived: start over.
            removeTap()
        }
        guard isTrusted() else {
            if !unavailableLogged {
                Log.warn("hotkeys unavailable: accessibility permission missing")
                unavailableLogged = true
            }
            return
        }
        let mask: CGEventMask = (1 << CGEventType.flagsChanged.rawValue) | (1 << CGEventType.keyDown.rawValue)
        // `userInfo` is an unretained pointer to `self`: the tap is removed before `self` goes
        // away (the monitor is never deallocated), and the tap does not retain it (no cycle).
        guard let port = CGEvent.tapCreate(
            tap: .cgSessionEventTap, place: .headInsertEventTap, options: .listenOnly,
            eventsOfInterest: mask, callback: hotkeyTapCallback,
            userInfo: Unmanaged.passUnretained(self).toOpaque()
        ) else {
            if !unavailableLogged {
                Log.warn("hotkeys unavailable: accessibility permission missing")
                unavailableLogged = true
            }
            return
        }
        let src = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, port, 0)
        CFRunLoopAddSource(CFRunLoopGetMain(), src, .commonModes)
        CGEvent.tapEnable(tap: port, enable: true)
        tap = port
        source = src
        unavailableLogged = false
    }

    private func removeTap() {
        guard let port = tap else { return }
        CGEvent.tapEnable(tap: port, enable: false)
        if let src = source { CFRunLoopRemoveSource(CFRunLoopGetMain(), src, .commonModes) }
        CFMachPortInvalidate(port)
        tap = nil
        source = nil
    }

    func handle(type: CGEventType, event: CGEvent) {
        // The keys « Dicter ici » types are not the user's: they make no shortcut.
        if event.getIntegerValueField(.eventSourceUserData) == SyntheticKeys.mark { return }
        switch type {
        case .tapDisabledByTimeout, .tapDisabledByUserInput:
            // Held keys may have been missed: end any hold before listening again.
            emit(matcher.releaseAll())
            if let port = tap { CGEvent.tapEnable(tap: port, enable: true) }
        case .flagsChanged:
            let code = event.getIntegerValueField(.keyboardEventKeycode)
            guard let m = Self.modifier(forKeyCode: code) else { return }
            let input: KeyInput = Self.isDown(keyCode: code, flags: event.flags) ? .down(m) : .up(m)
            feed(input)
        case .keyDown:
            feed(.other)
        default:
            break
        }
    }

    private func feed(_ input: KeyInput) {
        let input = Self.effectiveInput(input, secureInput: isSecureInput())
        emit(matcher.feed(input, atMs: DispatchTime.now().uptimeNanoseconds / 1_000_000))
    }

    private func emit(_ events: [(id: String, pressed: Bool)]) {
        for e in events {
            if e.pressed { Log.info("hotkey \(e.id) pressed") }
            send(.hotkey(id: e.id, pressed: e.pressed))
        }
    }
}

/// C callback of the tap. Always returns the event unchanged (listen-only).
private func hotkeyTapCallback(
    proxy: CGEventTapProxy, type: CGEventType, event: CGEvent, userInfo: UnsafeMutableRawPointer?
) -> Unmanaged<CGEvent>? {
    if let userInfo {
        Unmanaged<HotkeyMonitor>.fromOpaque(userInfo).takeUnretainedValue().handle(type: type, event: event)
    }
    return Unmanaged.passUnretained(event)
}
