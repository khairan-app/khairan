// Every call of the sound engine goes through this, on the iPhone and on the Apple Watch: an Objective-C exception it raises
// becomes a Swift error.

// The watch's app has no module of it: it compiles the file itself, with a bridging header.
#if canImport(KhairanCatcher)
  import KhairanCatcher
#endif

/// Keep `body` short: the exception goes through its Swift frames without releasing what they hold.
func guarded<T>(_ body: () throws -> T) throws -> T {
  var result: Result<T, any Error>?
  try KhairanCatcher.catching { result = Result { try body() } }
  return try result!.get()
}
