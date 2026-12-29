// The built-in microphone's level while another program has Apple's voice processing on (FaceTime, Safari, Firefox…).

import Foundation

/// macOS then hands the microphone to every other program as the raw channels of its array, 25 to 30 dB lower than its usual
/// single channel (`EchoCanceller.swift`): the sentences would pass for silence (`HallucinationFilter.silenceDb`). Gives that
/// level back, never above `ceiling`: should a Mac hand several channels over at their usual level, little is added.
struct ArrayMakeUp {
    /// 26 dB.
    static let gain: Float = 20
    /// -6 dBFS, for the loudest of the last seconds.
    static let ceiling: Float = 0.5
    /// How long a loud sound is remembered, in seconds.
    static let memory: Double = 3

    private var peak: Float = 0
    private var last = ArrayMakeUp.gain

    /// `samples`: a block of the array's channels, averaged.
    mutating func apply(to samples: [Float], sampleRate: Double) -> [Float] {
        guard !samples.isEmpty, sampleRate > 0 else { return samples }
        let loudest = samples.reduce(0) { max($0, abs($1)) }
        peak = max(loudest, peak * Float(exp(-Double(samples.count) / (sampleRate * Self.memory))))
        let gain = min(Self.gain, max(1, Self.ceiling / max(peak, .leastNormalMagnitude)))
        // Down at once, for what is loud now; up along the block.
        let from = min(last, gain)
        last = gain
        let step = (gain - from) / Float(samples.count)
        return samples.enumerated().map { $1 * (from + step * Float($0 + 1)) }
    }
}
