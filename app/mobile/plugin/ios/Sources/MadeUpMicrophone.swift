// A simulator has the computer's own microphone: it never opens. A made-up sound is copied in the recording instead,
// at the pace it would be heard. Compiled for simulators only: no phone holds it.

#if targetEnvironment(simulator)
  import AVFoundation

  final class Microphone {
    private let queue = DispatchQueue(label: "app.khairan.made-up")
    private var timer: (any DispatchSourceTimer)?
    private var file: SoundFile?
    private var player: AVAudioPlayer?

    /// `made-up` in the data folder: `sound.wav`, how many times faster than life in `speed`, and `event`, what
    /// happens to the microphone (`call`, `app`, `microphone`, `denied`), read once.
    func open(_ path: String, lost: @escaping (MicrophoneLost) -> Void, done: @escaping (MicrophoneAnswer) -> Void) {
      queue.async {
        self.stop()
        let folder = (0..<3).reduce(URL(fileURLWithPath: path)) { url, _ in url.deletingLastPathComponent() }.appendingPathComponent("made-up")
        if let event = Self.event(folder) { return done(MicrophoneLost(rawValue: event).map { .taken($0) } ?? .denied) }
        guard let sound = try? Data(contentsOf: folder.appendingPathComponent("sound.wav"), options: .alwaysMapped).dropFirst(44), sound.count > 3_200,
          let file = try? SoundFile(path: path)
        else { return done(.failed("no made-up sound")) }
        let speed = (try? String(contentsOf: folder.appendingPathComponent("speed"), encoding: .utf8)).flatMap { Double($0.trimmingCharacters(in: .whitespacesAndNewlines)) } ?? 1
        // From where the recording stands: a sound that lasts, played over and over.
        let written = (try? FileManager.default.attributesOfItem(atPath: path)[.size] as? Int) ?? 44
        let step = Int(3_200 * speed) & ~1
        var at = (max(written, 44) - 44) % sound.count
        self.stayAwake(folder)
        self.file = file
        let timer = DispatchSource.makeTimerSource(queue: self.queue)
        timer.schedule(deadline: .now() + .milliseconds(100), repeating: .milliseconds(100), leeway: .milliseconds(5))
        timer.setEventHandler {
          if let event = Self.event(folder) {
            self.stop()
            return lost(MicrophoneLost(rawValue: event) ?? .app)
          }
          var left = step
          while left > 0 {
            let from = sound.startIndex + at
            let count = min(left, sound.endIndex - from)
            try? file.add(sound[from..<from + count])
            left -= count
            at = (at + count) % sound.count
          }
        }
        timer.resume()
        self.timer = timer
        done(.open)
      }
    }

    func close(done: @escaping () -> Void) {
      queue.async {
        self.stop()
        done()
      }
    }

    private func stop() {
      timer?.cancel()
      timer = nil
      file?.close()
      file = nil
      player?.stop()
      player = nil
    }

    private static func event(_ folder: URL) -> String? {
      let url = folder.appendingPathComponent("event")
      guard let text = try? String(contentsOf: url, encoding: .utf8) else { return nil }
      try? FileManager.default.removeItem(at: url)
      return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// An app that records goes on with the screen locked; one that plays does too, and plays nothing here.
    private func stayAwake(_ folder: URL) {
      try? AVAudioSession.sharedInstance().setCategory(.playback, options: [.mixWithOthers])
      try? AVAudioSession.sharedInstance().setActive(true)
      player = try? AVAudioPlayer(contentsOf: folder.appendingPathComponent("sound.wav"))
      player?.volume = 0
      player?.numberOfLoops = -1
      player?.play()
    }
  }
#endif
