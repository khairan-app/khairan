// Echo cancellation on the microphone: on loudspeakers, takes the call's sound (the tap's, `them`) out of what the microphone
// hears (`me`). Same code as on Linux and Windows (WebRTC AEC3, `crates/khairan-aec`).
//
// Not Apple's voice processing (`setVoiceProcessingEnabled`, VoiceProcessingIO): while a program has it on, macOS hands the
// built-in microphone to every other one as the raw channels of its array, 25 to 30 dB lower. Teams then sent the voice of
// whoever used Khairan as if from far away (D-038).

import Foundation
import KhairanAEC

/// Thread-safe: the tap and the microphone each come on a queue of their own.
final class EchoCanceller {
    private let lock = NSLock()
    private let handle: OpaquePointer

    init?() {
        guard let handle = khairan_aec_new() else { return nil }
        self.handle = handle
    }

    deinit {
        khairan_aec_free(handle)
    }

    /// The call's sound, 16 kHz mono, as it is played.
    func render(_ samples: [Float]) {
        lock.lock()
        defer { lock.unlock() }
        samples.withUnsafeBufferPointer { khairan_aec_render(handle, $0.baseAddress, $0.count) }
    }

    /// The microphone, 16 kHz mono: returns it without the echo, in whole blocks of 10 ms, 60 ms late. When the call's
    /// sound is late, nothing comes for 250 ms at most, then everything at once.
    func capture(_ samples: [Float]) -> [Float] {
        lock.lock()
        defer { lock.unlock() }
        var count = 0
        let out = samples.withUnsafeBufferPointer { khairan_aec_capture(handle, $0.baseAddress, $0.count, &count) }
        return Array(UnsafeBufferPointer(start: out, count: count))
    }

    /// The microphone's last instants, not returned by `capture` yet, as they came.
    var waiting: [Float] {
        lock.lock()
        defer { lock.unlock() }
        var count = 0
        let out = khairan_aec_waiting(handle, &count)
        return Array(UnsafeBufferPointer(start: out, count: count))
    }

    /// Whether this output calls for it: yes but for headphones. With no echo to remove, it lowers the voice for its first
    /// seconds each time the others speak. `KHAIRAN_AEC=0|1` forces it, as on the other systems.
    static func wanted(headphones: Bool?, environment: [String: String] = ProcessInfo.processInfo.environment) -> Bool {
        switch environment["KHAIRAN_AEC"] ?? environment["STENO_AEC"] {
        case "0": return false
        case "1": return true
        default: return headphones != true
        }
    }
}
