import Foundation
import ImageIO
import Testing
import UniformTypeIdentifiers

@testable import Phone

private func temporary() -> URL {
  let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
  try! FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  return folder
}

@Suite struct ShareFolderTests {
  @Test func whatAThingIs() {
    let kind = { (types: [UTType], named: Bool) in SharedThing.of(types: types.map(\.identifier), named: named) }
    #expect(kind([.jpeg], false) == .file(UTType.jpeg.identifier))
    #expect(kind([.url], false) == .link)
    #expect(kind([.plainText], false) == .text, "a selection")
    #expect(kind([.plainText, .fileURL], true) == .file(UTType.plainText.identifier), "a .txt file")
    #expect(kind([UTType("net.daringfireball.markdown") ?? .plainText], true) == .file("net.daringfireball.markdown"))
    #expect(kind([.fileURL, .pdf], true) == .file(UTType.pdf.identifier), "the content, not where it is")
    #expect(kind([.url, .plainText], false) == .link)
    #expect(kind([], false) == .unreadable)
  }

  @Test func aNameStaysAName() {
    #expect(SharedThing.name("../../dehors.txt", type: nil) == "dehors.txt")
    #expect(SharedThing.name("..", type: nil) == "fichier")
    #expect(SharedThing.name("IMG_0001", type: UTType.heic.identifier) == "IMG_0001.heic")
    #expect(SharedThing.name("Plan.pdf", type: UTType.pdf.identifier) == "Plan.pdf")
    let long = SharedThing.name(String(repeating: "é", count: 400) + ".pdf", type: nil)
    #expect(long.hasSuffix(".pdf") && long.utf8.count <= 200)
  }

  @Test func theShareIsSeenOnlyOnceWholeAndHoldsTwentyThings() throws {
    let root = temporary()
    let source = temporary().appending(path: "a.txt")
    try Data("x".utf8).write(to: source)
    let share = try ShareFolder(root: root, now: Date(timeIntervalSince1970: 1_700_000_000))
    #expect(share.folder.lastPathComponent.hasSuffix(".part"))
    share.add(source, name: "a.txt")
    share.refuse("film.mov", "unreadable")
    for _ in 0..<20 { share.add(source, name: "a.txt") }
    let whole = try share.end(title: "Sujet", text: "Texte", url: "")
    #expect(!whole.lastPathComponent.contains("."))
    #expect(whole.lastPathComponent.hasPrefix("1700000000000-"))
    let written = try JSONSerialization.jsonObject(with: Data(contentsOf: whole.appending(path: "share.json"))) as! [String: Any]
    #expect(written["title"] as? String == "Sujet")
    #expect(written["show"] == nil, "an iPhone's note is not jumped to")
    #expect(written["more"] as? Int == 2)
    let items = written["items"] as! [[String: String]]
    #expect(items.count == 20)
    #expect(items[0]["file"] == "0/a.txt")
    #expect(items[1]["error"] == "unreadable")
    #expect(FileManager.default.fileExists(atPath: whole.appending(path: "0/a.txt").path))
  }

  @Test func aFileOverTheLimitIsNotCopied() throws {
    let source = temporary().appending(path: "grand.bin")
    FileManager.default.createFile(atPath: source.path, contents: nil)
    try FileHandle(forWritingTo: source).truncate(atOffset: 20 * 1024 * 1024 + 1)
    let share = try ShareFolder(root: temporary(), now: .now)
    #expect(share.add(source, name: "grand.bin") == "too_big")
    let whole = try share.end(title: "", text: "", url: "")
    #expect(!FileManager.default.fileExists(atPath: whole.appending(path: "0/grand.bin").path))
  }

  @Test func givenUpNothingStays() throws {
    let root = temporary()
    let share = try ShareFolder(root: root, now: .now)
    share.drop()
    #expect(try FileManager.default.contentsOfDirectory(atPath: root.path).isEmpty)
  }

  @Test func aPictureThatCannotBeConvertedStaysAsItCame() throws {
    let root = temporary()
    let source = temporary().appending(path: "IMG_2.heic")
    try Data("not a picture".utf8).write(to: source)
    let share = try ShareFolder(root: root, now: .now)
    share.add(source, name: "IMG_2.heic")
    let whole = try share.end(title: "", text: "", url: "")
    ShareFolder.convertPictures(root)
    let json = try JSONSerialization.jsonObject(with: Data(contentsOf: whole.appending(path: "share.json"))) as! [String: Any]
    #expect((json["items"] as! [[String: String]])[0]["file"] == "0/IMG_2.heic")
    let left = try FileManager.default.contentsOfDirectory(atPath: whole.appending(path: "0").path)
    #expect(left == ["IMG_2.heic"])
  }

  @Test func aPictureOfAnIPhoneBecomesAJPEGAsFromANote() throws {
    let root = temporary()
    let source = temporary().appending(path: "IMG_1.heic")
    let context = CGContext(
      data: nil, width: 8, height: 8, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    let written = CGImageDestinationCreateWithURL(source as CFURL, UTType.heic.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(written, context.makeImage()!, nil)
    #expect(CGImageDestinationFinalize(written))
    let share = try ShareFolder(root: root, now: .now)
    share.add(source, name: "IMG_1.heic")
    let whole = try share.end(title: "", text: "", url: "")
    ShareFolder.convertPictures(root)
    let json = try JSONSerialization.jsonObject(with: Data(contentsOf: whole.appending(path: "share.json"))) as! [String: Any]
    let item = (json["items"] as! [[String: String]])[0]
    #expect(item["name"] == "IMG_1.jpg" && item["file"] == "0/IMG_1.jpg")
    let jpeg = try Data(contentsOf: whole.appending(path: "0/IMG_1.jpg"))
    #expect(Array(jpeg.prefix(2)) == [0xFF, 0xD8])
    #expect(!FileManager.default.fileExists(atPath: whole.appending(path: "0/IMG_1.heic").path))
  }
}
