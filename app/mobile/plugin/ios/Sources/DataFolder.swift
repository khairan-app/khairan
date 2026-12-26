// The folder of the database: never copied to iCloud or to a computer's backup, and unreadable
// until the phone was unlocked once since it started.

import Foundation

enum DataFolder {
  static func protect(_ folder: URL) throws {
    var folder = folder
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try folder.setResourceValues(values)
    let files = FileManager.default
    let protection: [FileAttributeKey: Any] = [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication]
    try files.setAttributes(protection, ofItemAtPath: folder.path)
    // What was there before the folder was protected; what comes after takes the folder's.
    for case let item as URL in files.enumerator(at: folder, includingPropertiesForKeys: nil) ?? .init() {
      try? files.setAttributes(protection, ofItemAtPath: item.path)
    }
  }
}
