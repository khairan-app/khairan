// What the network costs the user.

import Network

enum NetworkCost {
  /// Whether what goes by the Internet may be counted to them: mobile data, the connection another phone shares, or their « Low
  /// Data Mode ». The first thing iOS tells whoever follows the network is where it is now.
  static func isCounted() async -> Bool {
    for await path in NWPathMonitor() { return path.isExpensive || path.isConstrained }
    return true
  }
}
