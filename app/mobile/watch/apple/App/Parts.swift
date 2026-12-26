// Which microphone and which link: a simulator has the computer's own microphone, which never opens.

import Foundation

enum Parts {
  static func make(_ folder: URL) -> (any Ear, any Link) {
    #if targetEnvironment(simulator)
      let by = folder.appending(path: "made-up")
      return (MadeUpEar(by), MadeUpLink(by))
    #else
      return (WatchMicrophone(), PhoneLink())
    #endif
  }
}
