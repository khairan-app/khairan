// The sound the user keeps: the recording made small, on this phone and nowhere else.

import AVFoundation

enum KeptSound {
  /// AAC, 32 kbit/s: 45 minutes in 11 MB.
  static func encode(_ from: URL, to: URL) throws {
    let sound = try AVAudioFile(forReading: from)
    let made = try AVAudioFile(
      forWriting: to,
      settings: [
        AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: sound.fileFormat.sampleRate, AVNumberOfChannelsKey: 1,
        AVEncoderBitRateKey: 32_000,
      ])
    guard let piece = AVAudioPCMBuffer(pcmFormat: sound.processingFormat, frameCapacity: 1 << 16) else { return }
    while sound.framePosition < sound.length {
      try sound.read(into: piece)
      if piece.frameLength == 0 { break }
      try made.write(from: piece)
    }
    made.close()
  }
}
