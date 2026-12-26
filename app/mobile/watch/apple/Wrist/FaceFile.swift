// The one file the widgets read. The app writes it, and they cannot open anything else of the app.

import Foundation

enum FaceFile {
  /// The folder that the app and its widgets share, declared in both entitlements.
  private static var file: URL? {
    FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: "group.app.khairan.mobile")?.appending(path: "face.json")
  }

  static func read() -> OnFace { file.flatMap { try? Data(contentsOf: $0) }.flatMap { try? JSONDecoder().decode(OnFace.self, from: $0) } ?? OnFace() }

  static func write(_ shown: OnFace) throws {
    guard let file else { return }
    #if os(watchOS)
      let how: Data.WritingOptions = [.atomic, .completeFileProtectionUntilFirstUserAuthentication]
    #else
      let how: Data.WritingOptions = .atomic
    #endif
    try JSONEncoder().encode(shown).write(to: file, options: how)
  }
}
