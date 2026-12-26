// A note as a PDF: the page the app wrote for paper, laid out on A4 sheets by a web view that is
// never shown, runs no script and loads nothing from outside.

import UIKit
import WebKit

final class PdfMaker: NSObject, WKNavigationDelegate {
  private static let sheet = CGRect(x: 0, y: 0, width: 595.2, height: 841.8)
  private static let margin: CGFloat = 48

  private final class A4: UIPrintPageRenderer {
    override var paperRect: CGRect { PdfMaker.sheet }
    override var printableRect: CGRect { PdfMaker.sheet.insetBy(dx: PdfMaker.margin, dy: PdfMaker.margin) }
  }

  private var page: WKWebView?
  private var done: ((Result<URL, Error>) -> Void)?
  private var file: URL?

  /// Writes the PDF in the temporary folder, under the title's own name.
  func make(title: String, html: String, done: @escaping (Result<URL, Error>) -> Void) {
    // One at a time: a second request takes the place of the first.
    finish(.failure(CancellationError()))
    let settings = WKWebViewConfiguration()
    settings.defaultWebpagePreferences.allowsContentJavaScript = false
    settings.websiteDataStore = .nonPersistent()
    let page = WKWebView(frame: Self.sheet, configuration: settings)
    page.navigationDelegate = self
    self.page = page
    self.done = done
    file = FileManager.default.temporaryDirectory.appendingPathComponent(Self.fileName(title))
    page.loadHTMLString(html, baseURL: nil)
  }

  func webView(_ page: WKWebView, didFinish navigation: WKNavigation!) {
    guard let file else { return }
    let sheets = A4()
    sheets.addPrintFormatter(page.viewPrintFormatter(), startingAtPageAt: 0)
    let pdf = UIGraphicsPDFRenderer(bounds: Self.sheet)
    do {
      try pdf.writePDF(to: file) { context in
        sheets.prepare(forDrawingPages: NSRange(location: 0, length: sheets.numberOfPages))
        for n in 0..<max(1, sheets.numberOfPages) {
          context.beginPage()
          if n < sheets.numberOfPages { sheets.drawPage(at: n, in: Self.sheet) }
        }
      }
      finish(.success(file))
    } catch {
      finish(.failure(error))
    }
  }

  func webView(_ page: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { finish(.failure(error)) }

  func webView(_ page: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
    finish(.failure(error))
  }

  private func finish(_ result: Result<URL, Error>) {
    let done = done
    self.done = nil
    page = nil
    file = nil
    done?(result)
  }

  private static func fileName(_ title: String) -> String {
    let kept = title.components(separatedBy: CharacterSet(charactersIn: "/\\:?%*|\"<>").union(.controlCharacters).union(.newlines))
      .joined(separator: " ").trimmingCharacters(in: .whitespaces.union(CharacterSet(charactersIn: ".")))
    return "\(kept.isEmpty ? "Note" : String(kept.prefix(80))).pdf"
  }
}
