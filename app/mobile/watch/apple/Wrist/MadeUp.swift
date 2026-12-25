#if targetEnvironment(simulator) || os(macOS)
  // For developers only: a made-up sound instead of the computer's microphone, and the words of the link over a socket to the iPhone's
  // simulator (`wrist.rs`, `made_up`). None of it is in an app for users.

  import Foundation
  import Network

  /// In `folder`, by hand: `sound.wav`, `speed`, `event` (`call`, `app`, `microphone`, `denied`, read once), `away`, `lose` (how many
  /// of the next pieces never arrive), `damage`, `slow` (seconds a piece takes).
  final class MadeUpEar: Ear, @unchecked Sendable {
    private let folder: URL
    private let queue = DispatchQueue(label: "khairan.made-up")
    private var timer: DispatchSourceTimer?
    /// Samples heard since the app started: the sound goes on after a pause.
    private var at = 0

    init(_ folder: URL) { self.folder = folder }

    private func text(_ name: String) -> String? {
      (try? String(contentsOf: folder.appending(path: name), encoding: .utf8))?.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func event() -> String? {
      defer { try? FileManager.default.removeItem(at: folder.appending(path: "event")) }
      return text("event")
    }

    func open(hear: @escaping @Sendable ([Int16]) -> Void, lost: @escaping @Sendable (String) -> Void) -> String {
      close()
      if let event = event() { return event }
      guard let sound = try? Data(contentsOf: folder.appending(path: "sound.wav"), options: .alwaysMapped), sound.count > 3_244 else { return "microphone" }
      let speed = text("speed").flatMap(Double.init) ?? 1
      let samples = (sound.count - 44) / 2
      let timer = DispatchSource.makeTimerSource(queue: queue)
      timer.schedule(deadline: .now() + 0.1, repeating: 0.1)
      timer.setEventHandler { [weak self] in
        guard let self, self.timer != nil else { return }
        if let event = self.event() {
          self.timer?.cancel()
          self.timer = nil
          return lost(event)
        }
        let count = Int(Double(rate) * speed / 10)
        let part = sound.withUnsafeBytes { bytes in
          (0..<count).map { Int16(littleEndian: bytes.loadUnaligned(fromByteOffset: 44 + (self.at + $0) % samples * 2, as: Int16.self)) }
        }
        self.at += count
        hear(part)
      }
      self.timer = timer
      timer.resume()
      return "open"
    }

    func close() {
      queue.sync {
        timer?.cancel()
        timer = nil
      }
    }
  }

  final class MadeUpLink: Link, @unchecked Sendable {
    private struct Away: Error {}
    private let folder: URL

    init(_ folder: URL) { self.folder = folder }

    var near: Bool { !FileManager.default.fileExists(atPath: folder.appending(path: "away").path) }

    func ask(_ text: Data) async throws -> Data { try await say(text, Data()) }

    private func once(_ name: String) -> Bool {
      let file = folder.appending(path: name)
      guard let left = (try? String(contentsOf: file, encoding: .utf8)).flatMap({ Int($0.trimmingCharacters(in: .whitespacesAndNewlines)) }) else { return false }
      if left <= 1 { try? FileManager.default.removeItem(at: file) } else { try? "\(left - 1)".write(to: file, atomically: true, encoding: .utf8) }
      return true
    }

    func send(_ file: URL, _ text: Data) async throws {
      let slow = (try? String(contentsOf: folder.appending(path: "slow"), encoding: .utf8)).flatMap { Double($0.trimmingCharacters(in: .whitespacesAndNewlines)) }
      if let slow { try await Task.sleep(for: .seconds(slow)) }
      if once("lose") { return }
      var bytes = try Data(contentsOf: file)
      if once("damage") { bytes[bytes.count / 2] &+= 1 }
      _ = try await say(text, bytes)
    }

    private func length(_ count: Int) -> Data { withUnsafeBytes(of: UInt32(count).bigEndian) { Data($0) } }

    private func say(_ text: Data, _ file: Data) async throws -> Data {
      guard near else { throw Away() }
      let link = NWConnection(host: "127.0.0.1", port: 47_815, using: .tcp)
      defer { link.cancel() }
      link.start(queue: .global())
      let all = length(text.count) + length(file.count) + text + file
      let late = Task {
        try await Task.sleep(for: .seconds(10))
        link.cancel()
      }
      defer { late.cancel() }
      try await withCheckedThrowingContinuation { (sent: CheckedContinuation<Void, Error>) in
        link.send(content: all, completion: .contentProcessed { if let error = $0 { sent.resume(throwing: error) } else { sent.resume() } })
      }
      let count = try await read(link, 4).withUnsafeBytes { Int(UInt32(bigEndian: $0.loadUnaligned(as: UInt32.self))) }
      return count == 0 ? Data() : try await read(link, count)
    }

    private func read(_ link: NWConnection, _ count: Int) async throws -> Data {
      try await withCheckedThrowingContinuation { came in
        link.receive(minimumIncompleteLength: count, maximumLength: count) { data, _, _, error in
          if let data, data.count == count { came.resume(returning: data) } else { came.resume(throwing: error ?? Away()) }
        }
      }
    }
  }
#endif
