// The sound of the wrist's microphone, compressed: AAC-LC, 16 kHz, one channel, about 32 kbit/s, 14 MB an hour. Each frame
// has an ADTS header of its own: a file of whole frames is read by itself wherever it was cut, and files read one after the
// other give the sound back to the sample.

import AVFoundation

let rate = 16_000
/// Samples in a frame.
let frameSamples = 1024

/// What turns samples into frames, one after the other.
protocol FrameMaker: AnyObject {
  /// Samples to leave out at the beginning of what the frames give back.
  var skip: Int { get }
  /// The frames that are ready: fewer than were given, a few hundredths of a second are kept.
  func add(_ samples: [Int16]) throws -> [Data]
  /// Those that are left. Nothing is added after.
  func finish() throws -> [Data]
}

enum SoundError: Error {
  case noEncoder
  case encoder
}

/// The header of a frame of `count` bytes: AAC-LC, 16 kHz, one channel, no sum.
func adts(_ count: Int) -> Data {
  let all = count + 7
  return Data([
    0xFF, 0xF1, 0x60, 0x40 | UInt8(all >> 11), UInt8((all >> 3) & 0xFF), UInt8((all & 7) << 5) | 0x1F, 0xFC,
  ])
}

/// How many bytes of `data` are whole frames, and how many frames: a file the app was writing when it was stopped may end in
/// the middle of one.
func wholeFrames(_ data: Data) -> (bytes: Int, frames: Int) {
  let bytes = [UInt8](data)
  var at = 0
  var frames = 0
  while at + 7 <= bytes.count, bytes[at] == 0xFF, bytes[at + 1] == 0xF1 {
    let size = Int(bytes[at + 3] & 3) << 11 | Int(bytes[at + 4]) << 3 | Int(bytes[at + 5]) >> 5
    if size < 8 || at + size > bytes.count { break }
    at += size
    frames += 1
  }
  return (at, frames)
}

/// The system's own encoder.
final class SystemFrames: FrameMaker {
  private let converter: AVAudioConverter
  private let sound: AVAudioFormat
  private(set) var skip = 0

  init() throws {
    var packed = AudioStreamBasicDescription()
    packed.mSampleRate = Double(rate)
    packed.mFormatID = kAudioFormatMPEG4AAC
    packed.mFramesPerPacket = UInt32(frameSamples)
    packed.mChannelsPerFrame = 1
    guard let sound = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: Double(rate), channels: 1, interleaved: true),
      let packedFormat = AVAudioFormat(streamDescription: &packed), let converter = AVAudioConverter(from: sound, to: packedFormat)
    else { throw SoundError.noEncoder }
    converter.bitRate = 32_000
    self.converter = converter
    self.sound = sound
    skip = Int(converter.primeInfo.leadingFrames)
  }

  func add(_ samples: [Int16]) throws -> [Data] { try run(samples, last: false) }

  func finish() throws -> [Data] { try run([], last: true) }

  private func run(_ samples: [Int16], last: Bool) throws -> [Data] {
    // `convert` calls the closure before it returns, never from elsewhere.
    nonisolated(unsafe) var given = samples.isEmpty ? nil : try buffer(samples)
    var frames: [Data] = []
    while true {
      let out = AVAudioCompressedBuffer(format: converter.outputFormat, packetCapacity: 16, maximumPacketSize: converter.maximumOutputPacketSize)
      var failure: NSError?
      let status = converter.convert(to: out, error: &failure) { _, state in
        if let next = given {
          given = nil
          state.pointee = .haveData
          return next
        }
        state.pointee = last ? .endOfStream : .noDataNow
        return nil
      }
      if status == .error { throw failure ?? SoundError.encoder }
      if let packets = out.packetDescriptions {
        for at in 0..<Int(out.packetCount) {
          let packet = packets[at]
          let bytes = Data(bytes: out.data + Int(packet.mStartOffset), count: Int(packet.mDataByteSize))
          frames.append(adts(bytes.count) + bytes)
        }
      }
      if status != .haveData || out.packetCount == 0 { return frames }
    }
  }

  private func buffer(_ samples: [Int16]) throws -> AVAudioPCMBuffer {
    guard let buffer = AVAudioPCMBuffer(pcmFormat: sound, frameCapacity: AVAudioFrameCount(samples.count)), let to = buffer.int16ChannelData
    else { throw SoundError.encoder }
    buffer.frameLength = AVAudioFrameCount(samples.count)
    samples.withUnsafeBufferPointer { from in
      if let base = from.baseAddress { to[0].update(from: base, count: samples.count) }
    }
    return buffer
  }
}
