// The end of a meeting's recording: 16 kHz, one channel, 16 bits. It is only ever made longer: a file cut anywhere,
// by the end of the app or of the phone, holds all that was heard until then.

import Foundation

final class SoundFile {
  static let rate = 16_000.0
  /// Longest stretch only the system's memory holds, in bytes: what the phone going off would lose.
  private static let unsaved = Int(rate) * 2

  private let handle: FileHandle
  private var pending = 0

  init(path: String) throws {
    handle = try FileHandle(forWritingTo: URL(fileURLWithPath: path))
    try handle.seekToEnd()
  }

  func add(_ sound: Data) throws {
    try handle.write(contentsOf: sound)
    pending += sound.count
    if pending >= Self.unsaved {
      try handle.synchronize()
      pending = 0
    }
  }

  func close() {
    try? handle.synchronize()
    try? handle.close()
  }
}
