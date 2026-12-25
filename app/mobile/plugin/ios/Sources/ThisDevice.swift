// What names this iPhone.

import Security
import UIKit

struct ThisDevice: Encodable {
  /// « iPhone »: iOS keeps the user's own name for it.
  let name: String
  let machine: String?

  @MainActor
  static func read() -> ThisDevice { ThisDevice(name: UIDevice.current.name, machine: machine()) }

  /// An id made at the first start, in the part of the keychain that no backup and no move to another iPhone takes. The
  /// one iOS gives (`identifierForVendor`) changes when the app is installed again.
  private static func machine() -> String? {
    let key: [CFString: Any] = [
      kSecClass: kSecClassGenericPassword,
      kSecAttrService: "app.khairan.mobile.device",
      kSecAttrAccount: "machine",
    ]
    var found: CFTypeRef?
    let query = key.merging([kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne]) { $1 }
    if SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let data = found as? Data {
      return String(data: data, encoding: .utf8)
    }
    let made = UUID().uuidString
    let item = key.merging([kSecValueData: Data(made.utf8), kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]) { $1 }
    return SecItemAdd(item as CFDictionary, nil) == errSecSuccess ? made : nil
  }
}
