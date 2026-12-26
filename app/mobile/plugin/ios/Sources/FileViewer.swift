// A file attached to a note, shown by the system's viewer.

import QuickLook
import UIKit

final class FileViewer: NSObject, QLPreviewControllerDataSource {
  private var file: URL?

  func show(_ file: URL, from screen: UIViewController) {
    self.file = file
    let viewer = QLPreviewController()
    viewer.dataSource = self
    screen.present(viewer, animated: true)
  }

  func numberOfPreviewItems(in controller: QLPreviewController) -> Int { file == nil ? 0 : 1 }

  func previewController(_ controller: QLPreviewController, previewItemAt index: Int) -> QLPreviewItem {
    (file ?? URL(fileURLWithPath: "/")) as NSURL
  }
}
