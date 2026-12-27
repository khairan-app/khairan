// What another app shares with Khairan (#1459): the folder where the extension of the share sheet leaves it, which the app
// reads (`app/mobile/src/shared.rs`), and how it is written. Compiled twice, in the plugin and in the extension
// (`gen/apple/Share`). The extension is ended at about 120 MB: files are copied by their address, never read whole.

import Foundation
import ImageIO
import UniformTypeIdentifiers

/// What one of the things given by the other app is.
enum SharedThing: Equatable {
  /// A file, to be copied as this type.
  case file(String)
  case link
  case text
  case unreadable

  /// `types`: what the provider offers, best first. `named`: it says the name of a file.
  static func of(types: [String], named: Bool) -> SharedThing {
    let known = types.compactMap { UTType($0) }
    let filed = named || known.contains { $0.conforms(to: .fileURL) }
    // Where a file is says nothing of what it holds.
    let content = types.first { UTType($0).map { !$0.conforms(to: .url) } ?? true }
    if let content, let type = UTType(content), type.conforms(to: .image) || type.conforms(to: .audiovisualContent) { return .file(content) }
    if !filed {
      if known.contains(where: { $0.conforms(to: .url) }) { return .link }
      if known.contains(where: { $0.conforms(to: .plainText) }) { return .text }
    }
    return content.map { .file($0) } ?? .unreadable
  }

  /// The last part of what the other app calls it, with the extension of its type when it has none.
  static func name(_ said: String?, type: String?) -> String {
    let last = (said ?? "").split(whereSeparator: { $0 == "/" || $0 == "\\" }).last.map(String.init) ?? ""
    var name = String(String.UnicodeScalarView(last.unicodeScalars.filter { !CharacterSet.controlCharacters.contains($0) }))
      .trimmingCharacters(in: CharacterSet(charactersIn: " ."))
    if name.isEmpty { name = "fichier" }
    var end = (name as NSString).pathExtension
    if end.isEmpty, let known = type.flatMap({ UTType($0)?.preferredFilenameExtension }) { end = known }
    var stem = (name as NSString).pathExtension.isEmpty ? name : (name as NSString).deletingPathExtension
    if end.utf8.count > 10 { (stem, end) = (name, "") }
    let dotted = end.isEmpty ? "" : "." + end
    while (stem + dotted).utf8.count > 200 { stem.removeLast() }
    return stem + dotted
  }

  /// A note's attachment holds 20 MB; what « Importer des notes » reads may be a whole archive.
  static func mostBytes(_ name: String) -> Int {
    ["md", "markdown", "txt", "zip"].contains((name as NSString).pathExtension.lowercased()) ? 256 << 20 : 20 << 20
  }
}

/// One share being written: a folder whose name ends in `.part` until `end`. One thing is added at a time: the sheet waits
/// for each.
final class ShareFolder: @unchecked Sendable {
  static let group = "group.app.khairan.mobile"
  /// Heard by the app, if it runs, when something was shared.
  static let shared = "app.khairan.mobile.shared"
  static let most = 20

  /// `nil`: the app was built without the right to share a folder, and nothing can be kept.
  static var root: URL? {
    FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?.appending(path: "shares", directoryHint: .isDirectory)
  }

  let folder: URL
  private var items: [[String: String]] = []
  private var more = 0
  /// Why it could not be written: there is no room.
  private(set) var full = false

  /// In no backup, and unreadable until the phone was unlocked once since it started, as the data of the app.
  static func protect(_ folder: URL) throws {
    var folder = folder
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try folder.setResourceValues(values)
    #if os(iOS)
      try FileManager.default.setAttributes(
        [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication], ofItemAtPath: folder.path)
    #endif
  }

  init(root: URL, now: Date) throws {
    try Self.protect(root)
    let name = "\(Int(now.timeIntervalSince1970 * 1000))-\(UUID().uuidString.lowercased()).part"
    folder = root.appending(path: name, directoryHint: .isDirectory)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
  }

  /// Copies the file at `source` as the next thing. The answer: why it was not (`too_big`, `no_room`, `unreadable`).
  @discardableResult
  func add(_ source: URL, name: String) -> String? {
    let name = SharedThing.name(name, type: nil)
    guard items.count < Self.most else {
      more += 1
      return nil
    }
    guard let size = try? source.resourceValues(forKeys: [.fileSizeKey]).fileSize else { return refuse(name, "unreadable") }
    guard size <= SharedThing.mostBytes(name) else { return refuse(name, "too_big") }
    let number = "\(items.count)"
    do {
      let sub = folder.appending(path: number, directoryHint: .isDirectory)
      try FileManager.default.createDirectory(at: sub, withIntermediateDirectories: true)
      try FileManager.default.copyItem(at: source, to: sub.appending(path: name))
    } catch {
      let no = (error as NSError).code == NSFileWriteOutOfSpaceError
      full = full || no
      return refuse(name, no ? "no_room" : "unreadable")
    }
    items.append(["name": name, "file": "\(number)/\(name)"])
    return nil
  }

  @discardableResult
  func refuse(_ name: String, _ why: String) -> String {
    if items.count < Self.most { items.append(["name": name, "error": why]) } else { more += 1 }
    return why
  }

  /// Whole: renamed, and the app may take it.
  @discardableResult
  func end(title: String, text: String, url: String) throws -> URL {
    let written: [String: Any] = ["title": title, "text": text, "url": url, "items": items, "more": more]
    try JSONSerialization.data(withJSONObject: written).write(to: folder.appending(path: "share.json"), options: .atomic)
    let whole = folder.deletingLastPathComponent().appending(path: folder.deletingPathExtension().lastPathComponent, directoryHint: .isDirectory)
    try FileManager.default.moveItem(at: folder, to: whole)
    return whole
  }

  func drop() {
    try? FileManager.default.removeItem(at: folder)
  }

  /// `false`: not a picture, or one that a note could not hold as a JPEG. It then stays as it came, within the limit.
  private static func convert(_ from: URL, to jpeg: URL) -> Bool {
    for quality in [0.9, 0.7] {
      guard let source = CGImageSourceCreateWithURL(from as CFURL, nil), CGImageSourceGetCount(source) > 0,
        let to = CGImageDestinationCreateWithURL(jpeg as CFURL, UTType.jpeg.identifier as CFString, 1, nil)
      else { break }
      CGImageDestinationAddImageFromSource(to, source, 0, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
      if CGImageDestinationFinalize(to), let size = try? FileManager.default.attributesOfItem(atPath: jpeg.path)[.size] as? Int,
        size <= SharedThing.mostBytes(jpeg.lastPathComponent)
      {
        return true
      }
    }
    try? FileManager.default.removeItem(at: jpeg)
    return false
  }

  /// A note's picker gives a picture of an iPhone as a JPEG: a shared one is kept the same way. Done by the app, which has the
  /// memory for a whole photo; an extension has not.
  static func convertPictures(_ root: URL) {
    let files = FileManager.default
    for share in (try? files.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)) ?? [] where share.pathExtension.isEmpty {
      let list = share.appending(path: "share.json")
      guard let data = try? Data(contentsOf: list), var written = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
        var items = written["items"] as? [[String: String]]
      else { continue }
      var changed: [URL] = []
      for (at, item) in items.enumerated() {
        guard let file = item["file"], ["heic", "heif"].contains((file as NSString).pathExtension.lowercased()) else { continue }
        let jpeg = (file as NSString).deletingPathExtension + ".jpg"
        let from = share.appending(path: file)
        // A whole photo in memory at a time.
        guard autoreleasepool(invoking: { convert(from, to: share.appending(path: jpeg)) }) else { continue }
        items[at] = ["name": (jpeg as NSString).lastPathComponent, "file": jpeg]
        changed.append(from)
      }
      guard !changed.isEmpty else { continue }
      written["items"] = items
      // The list first: cut short here, the pictures are still where it says.
      guard (try? JSONSerialization.data(withJSONObject: written).write(to: list, options: .atomic)) != nil else { continue }
      for from in changed { try? files.removeItem(at: from) }
    }
  }
}
