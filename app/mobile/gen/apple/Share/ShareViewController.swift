// « Partager » to Khairan (#1459): shows what will be kept, and keeps it in the shared folder for the app. It shows only what
// it was just given, nothing of Khairan's. The system ends it at about 120 MB: nothing large is read whole here, files are
// copied by their address and pictures shown small.

import ImageIO
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// What the sheet shows.
@MainActor
final class Draft: ObservableObject {
  enum State: Equatable {
    case reading, ready
    /// The key of what to say.
    case failed(String)
  }

  struct Piece: Identifiable {
    let id = UUID()
    let name: String
    var picture: UIImage?
    var refused: String?
  }

  @Published var state = State.reading
  @Published var title = ""
  @Published var text = ""
  @Published var link = ""
  @Published var pieces: [Piece] = []
  @Published var more = false

  private var share: ShareFolder?

  /// Files of notes and nothing else go to « Importer des notes », which asks nothing of the user here.
  var forImport: Bool {
    let kept = pieces.filter { $0.refused == nil }
    return text.isEmpty && link.isEmpty && !kept.isEmpty
      && kept.allSatisfy { ["md", "markdown", "txt", "zip"].contains(($0.name as NSString).pathExtension.lowercased()) }
  }

  /// Something of it can be kept: with none, there will be no note.
  var keeps: Bool { !text.isEmpty || !link.isEmpty || pieces.contains { $0.refused == nil } }

  func load(_ items: [NSExtensionItem]) async {
    guard let root = ShareFolder.root, let share = try? ShareFolder(root: root, now: .now) else { return state = .failed("cannot") }
    self.share = share
    let providers = items.flatMap { $0.attachments ?? [] }
    more = providers.count > ShareFolder.most
    var texts: [String] = []
    for provider in providers.prefix(ShareFolder.most) {
      switch SharedThing.of(types: provider.registeredTypeIdentifiers, named: provider.suggestedName != nil) {
      case .link:
        if let url = await provider.url() {
          if link.isEmpty { link = url.absoluteString } else { texts.append(url.absoluteString) }
        }
      case .text:
        if let said = await provider.text() { texts.append(said) }
      case .file(let type):
        pieces.append(await copy(provider, type, into: share))
      case .unreadable:
        let name = SharedThing.name(provider.suggestedName, type: nil)
        share.refuse(name, "unreadable")
        pieces.append(Piece(name: name, refused: "unreadable"))
      }
    }
    // A browser names its page there: shown, and the user may change it.
    if !link.isEmpty { title = items.lazy.compactMap { $0.attributedContentText?.string }.first { $0 != self.link } ?? "" }
    if texts.isEmpty && link.isEmpty && pieces.isEmpty {
      texts = items.compactMap { $0.attributedContentText?.string }
    }
    text = String(texts.joined(separator: "\n\n").prefix(2_000_000))
    if share.full { return fail("full") }
    if text.isEmpty && link.isEmpty && pieces.isEmpty { return fail("nothing") }
    state = .ready
  }

  private func copy(_ provider: NSItemProvider, _ type: String, into share: ShareFolder) async -> Piece {
    let said = provider.suggestedName
    let (name, why): (String, String?) = await withCheckedContinuation { done in
      // The address is valid until this closure ends: copied here, without reading the file.
      _ = provider.loadFileRepresentation(forTypeIdentifier: type) { @Sendable url, _ in
        var name = SharedThing.name(said ?? url?.lastPathComponent, type: type)
        if let ext = url?.pathExtension, !ext.isEmpty, (name as NSString).pathExtension.isEmpty { name += "." + ext }
        guard let url else {
          share.refuse(name, "unreadable")
          return done.resume(returning: (name, "unreadable"))
        }
        done.resume(returning: (name, share.add(url, name: name)))
      }
    }
    var piece = Piece(name: name, refused: why)
    if why == nil, UTType(type)?.conforms(to: .image) == true {
      piece.picture = small(share.folder.appending(path: "\(pieces.count)/\(name)"))
    }
    return piece
  }

  private func small(_ file: URL) -> UIImage? {
    let options: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
      kCGImageSourceThumbnailMaxPixelSize: 200, kCGImageSourceShouldCacheImmediately: true,
    ]
    guard let source = CGImageSourceCreateWithURL(file as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary),
      let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    else { return nil }
    return UIImage(cgImage: image)
  }

  private func fail(_ why: String) {
    share?.drop()
    state = .failed(why)
  }

  /// `false`: what went wrong is shown.
  func save() -> Bool {
    do {
      try share?.end(title: title.trimmingCharacters(in: .whitespacesAndNewlines), text: text, url: link)
    } catch {
      fail((error as NSError).code == NSFileWriteOutOfSpaceError ? "full" : "cannot")
      return false
    }
    CFNotificationCenterPostNotification(
      CFNotificationCenterGetDarwinNotifyCenter(), CFNotificationName(ShareFolder.shared as CFString), nil, nil, true)
    return true
  }

  func giveUp() {
    share?.drop()
  }
}

extension NSItemProvider {
  @MainActor fileprivate func url() async -> URL? {
    await withCheckedContinuation { done in _ = loadObject(ofClass: URL.self) { @Sendable url, _ in done.resume(returning: url) } }
  }

  @MainActor fileprivate func text() async -> String? {
    await withCheckedContinuation { done in _ = loadObject(ofClass: String.self) { @Sendable text, _ in done.resume(returning: text) } }
  }
}

struct ShareSheetView: View {
  @ObservedObject var draft: Draft
  let close: (_ kept: Bool) -> Void

  var body: some View {
    NavigationStack {
      content
        .navigationTitle("Khairan")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
          switch draft.state {
          case .reading, .ready:
            ToolbarItem(placement: .cancellationAction) { Button("cancel") { close(false) } }
            ToolbarItem(placement: .confirmationAction) { Button("save") { if draft.save() { close(true) } }.disabled(draft.state != .ready || !draft.keeps) }
          default:
            ToolbarItem(placement: .confirmationAction) { Button("close") { close(true) } }
          }
        }
    }
  }

  @ViewBuilder private var content: some View {
    switch draft.state {
    case .reading: ProgressView("reading")
    case .failed(let why): say(why)
    case .ready:
      Form {
        if draft.keeps && !draft.forImport { TextField("field", text: $draft.title, axis: .vertical) }
        if !draft.text.isEmpty { Text(verbatim: String(draft.text.prefix(600))).lineLimit(5) }
        if !draft.link.isEmpty { Text(verbatim: draft.link).lineLimit(2).foregroundStyle(.secondary) }
        if draft.pieces.contains(where: { $0.picture != nil }) { pictures }
        ForEach(draft.pieces.filter { $0.picture == nil || $0.refused != nil }) { piece in
          if let why = piece.refused {
            Text(verbatim: String(format: NSLocalizedString(why, comment: ""), piece.name)).foregroundStyle(.red)
          } else {
            Label { Text(verbatim: piece.name).lineLimit(2) } icon: { Image(systemName: "doc") }
          }
        }
        if draft.more { Text("more").foregroundStyle(.red) }
        // Said before « Enregistrer », which closes at once.
        if draft.keeps { Section {} footer: { Text(LocalizedStringKey(draft.forImport ? "saved.import" : "saved")) } }
      }
    }
  }

  private var pictures: some View {
    ScrollView(.horizontal) {
      LazyHStack {
        ForEach(draft.pieces.filter { $0.picture != nil }) { piece in
          Image(uiImage: piece.picture!).resizable().scaledToFill().frame(width: 72, height: 72).clipShape(.rect(cornerRadius: 8))
            .accessibilityLabel(Text(verbatim: piece.name))
        }
      }
    }
  }

  private func say(_ key: String) -> some View {
    Text(LocalizedStringKey(key)).multilineTextAlignment(.center).padding()
  }
}

@objc(ShareViewController)
final class ShareViewController: UIViewController {
  private let draft = Draft()

  override func viewDidLoad() {
    super.viewDidLoad()
    let sheet = UIHostingController(
      rootView: ShareSheetView(draft: draft) { [weak self] kept in
        if !kept { self?.draft.giveUp() }
        self?.extensionContext?.completeRequest(returningItems: nil)
      })
    addChild(sheet)
    sheet.view.frame = view.bounds
    sheet.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    view.addSubview(sheet.view)
    sheet.didMove(toParent: self)
    let items = (extensionContext?.inputItems as? [NSExtensionItem]) ?? []
    Task { await draft.load(items) }
  }
}
