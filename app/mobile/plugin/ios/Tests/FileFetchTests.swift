import Foundation
import Testing

@testable import Phone

/// A server whose answers come when the test says so.
private final class Server: URLProtocol, @unchecked Sendable {
  nonisolated(unsafe) static var asked: [Server] = []
  static let lock = NSLock()

  static func configuration() -> URLSessionConfiguration {
    let how = URLSessionConfiguration.ephemeral
    how.protocolClasses = [Server.self]
    return how
  }

  static func request(_ n: Int) async throws -> Server {
    for _ in 0..<2_000 {
      if let there = lock.withLock({ asked.count > n ? asked[n] : nil }) { return there }
      try await Task.sleep(for: .milliseconds(5))
    }
    throw URLError(.timedOut)
  }

  func gives(_ text: String) {
    client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: 200, httpVersion: nil, headerFields: nil)!, cacheStoragePolicy: .notAllowed)
    client?.urlProtocol(self, didLoad: Data(text.utf8))
    client?.urlProtocolDidFinishLoading(self)
  }

  override class func canInit(with _: URLRequest) -> Bool { true }
  override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
  override func startLoading() { Self.lock.withLock { Self.asked.append(self) } }
  override func stopLoading() {}
}

private final class Ends: @unchecked Sendable {
  private let lock = NSLock()
  private var all: [String] = []
  func add(_ end: Result<String, any Error>) {
    lock.withLock { all.append((try? end.get()) == nil ? "failed" : "there") }
  }
  var list: [String] { lock.withLock { all } }
}

/// « En Wi-Fi seulement » turned off during a download: the same file is asked for over the other network.
@Test func aDownloadThatChangesNetworkIsNotTakenForItsFormerOne() async throws {
  let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
  try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  defer { try? FileManager.default.removeItem(at: folder) }
  let path = folder.appending(path: "voices.bin").path
  let files = FileFetch { _ in Server.configuration() }
  let (former, now) = (Ends(), Ends())
  files.fetch(FetchArgs(url: "https://example.org/voices.bin", path: path, cellular: false), progress: { _, _, _ in }, done: former.add)
  _ = try await Server.request(0)
  files.fetch(FetchArgs(url: "https://example.org/voices.bin", path: path, cellular: true), progress: { _, _, _ in }, done: now.add)
  let second = try await Server.request(1)
  // The end of the first one has all the time to come.
  try await Task.sleep(for: .milliseconds(300))
  #expect(now.list == [])
  second.gives("the voices")
  for _ in 0..<2_000 where now.list.isEmpty { try await Task.sleep(for: .milliseconds(5)) }
  #expect(now.list == ["there"])
  #expect(former.list == ["failed"])
  #expect(try String(contentsOfFile: path, encoding: .utf8) == "the voices")
}
