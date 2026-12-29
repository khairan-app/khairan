import CoreAudio
import KhairanAudioRT
import XCTest
@testable import KhairanAudioKit

final class ArrayMakeUpTests: XCTestCase {
    private let rate = 48_000.0

    /// `seconds` of a tone, in the blocks of 20 ms that the capture gives.
    private func played(_ makeUp: inout ArrayMakeUp, amplitude: Float, seconds: Double) -> [Float] {
        var out: [Float] = []
        for block in 0..<Int(seconds * 50) {
            out += makeUp.apply(to: (0..<960).map { amplitude * sinf(Float(block * 960 + $0) * 0.05) }, sampleRate: rate)
        }
        return out
    }

    func testAVoiceMadeQuietIsHeardAgain() {
        var makeUp = ArrayMakeUp()
        // -57 dBFS: under what passes for silence.
        let quiet: Float = 0.002
        XCTAssertLessThan(HallucinationFilter.rmsDb([quiet * 0.7]), HallucinationFilter.silenceDb)
        let heard = HallucinationFilter.rmsDb(played(&makeUp, amplitude: quiet, seconds: 1))
        XCTAssertEqual(heard, -57 + 26, accuracy: 1)
    }

    func testWhatIsLoudNeverSaturates() {
        var makeUp = ArrayMakeUp()
        _ = played(&makeUp, amplitude: 0.002, seconds: 1)
        // At its usual level, from its very first sample.
        let loud = played(&makeUp, amplitude: 0.3, seconds: 1)
        XCTAssertLessThanOrEqual(loud.map(abs).max() ?? 1, ArrayMakeUp.ceiling + 0.001)
        XCTAssertGreaterThan(loud.map(abs).max() ?? 0, 0.3)
        // Louder than the ceiling: as it came.
        XCTAssertEqual(played(&makeUp, amplitude: 0.9, seconds: 1).map(abs).max() ?? 0, 0.9, accuracy: 0.001)
    }

    func testAPauseBetweenTwoSentencesDoesNotRaiseTheNoise() {
        var makeUp = ArrayMakeUp()
        _ = played(&makeUp, amplitude: 0.3, seconds: 1)
        let pause = played(&makeUp, amplitude: 0.001, seconds: 1)
        XCTAssertLessThan(pause.map(abs).max() ?? 1, 0.003)
    }

    /// Another app turns Apple's voice processing on, then off, while Khairan listens.
    func testTheCaptureIsToldHowManyChannelsItAverages() throws {
        let ring = try XCTUnwrap(khairan_ring_create(1024))
        defer { khairan_ring_destroy(ring) }
        XCTAssertEqual(khairan_ring_channels(ring), 0)
        let input = AudioBufferList.allocate(maximumBuffers: 1)
        defer { free(input.unsafeMutablePointer) }
        var samples = [Float](repeating: 0.1, count: 6)
        for channels in [1, 3, 1] as [UInt32] {
            samples.withUnsafeMutableBytes { raw in
                input[0] = AudioBuffer(mNumberChannels: channels, mDataByteSize: UInt32(raw.count), mData: raw.baseAddress)
                XCTAssertEqual(khairan_ring_write_mono(ring, input.unsafePointer, 0, 1), 6 / channels)
            }
            XCTAssertEqual(khairan_ring_channels(ring), channels)
        }
    }
}
