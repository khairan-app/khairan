// The microphone of a meeting. What it hears goes to the disk as it comes, whatever happens to the page and to what
// writes the text. When the system takes it away, it stays closed: only the user opens it again.

import AVFoundation

/// Why the microphone stopped, or does not open: the words of the Rust side.
enum MicrophoneLost: String {
  case call, app, microphone
}

enum MicrophoneAnswer {
  case open
  case denied
  case taken(MicrophoneLost, String)
  case failed(String)

  var fields: [String: String] {
    switch self {
    case .open: ["state": "open"]
    case .denied: ["state": "denied"]
    case .taken(let by, let why): ["state": by.rawValue, "message": why]
    case .failed(let why): ["state": "failed", "message": why]
    }
  }

  var isOpen: Bool {
    if case .open = self { true } else { false }
  }
}

#if !targetEnvironment(simulator)
  final class Microphone {
    let interruption = Interruption()
    /// Everything happens here, but the sound, which comes on a thread of the system.
    private let queue = DispatchQueue(label: "app.khairan.microphone")
    private var engine: AVAudioEngine?
    private var writer: SoundWriter?
    private var watching: [any NSObjectProtocol] = []
    private var lost: ((MicrophoneLost) -> Void)?
    /// iOS closed the session itself, for a call or another app. It says when that is over to an app that leaves it so.
    private var taken = false
    private lazy var restart = Restart(on: queue)

    func open(_ path: String, lost: @escaping (MicrophoneLost) -> Void, done: @escaping (MicrophoneAnswer) -> Void) {
      queue.async {
        self.stop()
        self.taken = false
        self.interruption.forget()
        guard AVAudioApplication.shared.recordPermission == .granted else { return done(.denied) }
        do {
          self.writer = try SoundWriter(path: path) { [weak self] in self?.lose(.microphone) }
        } catch {
          return done(.failed(error.localizedDescription))
        }
        let session = AVAudioSession.sharedInstance()
        do {
          // What the phone plays stays in the user's headset, whose microphone is never used.
          try session.setCategory(.playAndRecord, mode: .default, options: [.mixWithOthers, .allowBluetoothA2DP])
          try? session.setPrefersNoInterruptionsFromSystemAlerts(true)
          try session.setActive(true)
          // Apple asks for an active session to choose an input.
          Self.useOwn()
        } catch {
          self.stop()
          let by = PhoneCall.isOn ? MicrophoneLost.call : .app
          if by == .call { self.interruption.begins(by) }
          return done(.taken(by, error.localizedDescription))
        }
        do {
          try self.listen()
        } catch {
          self.stop()
          return done(.failed(error.localizedDescription))
        }
        self.lost = lost
        self.watch()
        done(.open)
      }
    }

    /// All that was heard is on the disk when `done` is called.
    func close(done: @escaping () -> Void) {
      queue.async {
        self.stop()
        if !self.taken { try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation) }
        done()
      }
    }

    /// The phone's own microphone, whatever is plugged in: a headset that comes or goes does not stop a meeting.
    private static func useOwn() {
      let session = AVAudioSession.sharedInstance()
      try? session.setPreferredInput(session.availableInputs?.first { $0.portType == .builtInMic })
    }

    private func listen() throws {
      let engine = AVAudioEngine()
      let input = try guarded { engine.inputNode }
      let format = try guarded { input.outputFormat(forBus: 0) }
      guard format.sampleRate > 0, format.channelCount > 0, let writer else { throw CocoaError(.featureUnsupported) }
      try writer.hears(format)
      do {
        try guarded {
          input.installTap(onBus: 0, bufferSize: AVAudioFrameCount(format.sampleRate / 10), format: format) { buffer, _ in
            writer.add(buffer)
          }
          engine.prepare()
          try engine.start()
        }
      } catch {
        try? guarded { input.removeTap(onBus: 0) }
        throw error
      }
      self.engine = engine
    }

    private func silence() {
      try? guarded { engine?.inputNode.removeTap(onBus: 0) }
      try? guarded { engine?.stop() }
      engine = nil
    }

    private func stop() {
      lost = nil
      restart.cancel()
      watching.forEach(NotificationCenter.default.removeObserver)
      watching = []
      silence()
      writer?.close()
      writer = nil
    }

    private func lose(_ how: MicrophoneLost) {
      queue.async {
        guard let lost = self.lost else { return }
        self.stop()
        self.taken = how != .microphone
        self.interruption.begins(how)
        lost(how)
      }
    }

    private func watch() {
      let center = NotificationCenter.default
      func on(_ name: Notification.Name, _ then: @escaping (Notification) -> Void) {
        watching.append(center.addObserver(forName: name, object: nil, queue: nil, using: then))
      }
      on(AVAudioSession.interruptionNotification) { [weak self] note in
        // Its end opens nothing: the user goes on when they want to.
        guard note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt == AVAudioSession.InterruptionType.began.rawValue else { return }
        self?.lose(PhoneCall.isOn ? .call : .app)
      }
      on(.AVAudioEngineConfigurationChange) { [weak self] _ in self?.changed() }
      on(AVAudioSession.mediaServicesWereResetNotification) { [weak self] _ in self?.lose(.microphone) }
    }

    /// The system stopped the engine because something of the sound changed, a headset for instance. The phone's own microphone
    /// goes on at once, or a moment later.
    private func changed() {
      queue.async {
        guard self.lost != nil else { return }
        self.restart.begin(
          { [weak self] in
            guard let self else { return true }
            self.silence()
            Self.useOwn()
            return (try? self.listen()) != nil
          }, gaveUp: { [weak self] in self?.lose(.microphone) })
      }
    }
  }

  /// Brings what the microphone gives to the format of the recording.
  final class SoundWriter {
    private let file: SoundFile
    private let full: () -> Void
    private let lock = NSLock()
    private var converter: AVAudioConverter?
    private var closed = false

    /// `full`: the disk takes no more.
    init(path: String, full: @escaping () -> Void) throws {
      file = try SoundFile(path: path)
      self.full = full
    }

    func hears(_ format: AVAudioFormat) throws {
      guard let to = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: SoundFile.rate, channels: 1, interleaved: true),
        let converter = AVAudioConverter(from: format, to: to)
      else { throw CocoaError(.featureUnsupported) }
      lock.withLock { self.converter = converter }
    }

    func add(_ buffer: AVAudioPCMBuffer) {
      lock.lock()
      defer { lock.unlock() }
      guard !closed, let converter else { return }
      let room = AVAudioFrameCount(Double(buffer.frameLength) * SoundFile.rate / buffer.format.sampleRate) + 64
      guard let out = AVAudioPCMBuffer(pcmFormat: converter.outputFormat, frameCapacity: room) else { return }
      var given = false
      converter.convert(to: out, error: nil) { _, status in
        status.pointee = given ? .noDataNow : .haveData
        defer { given = true }
        return given ? nil : buffer
      }
      guard out.frameLength > 0, let samples = out.int16ChannelData?[0] else { return }
      do {
        try file.add(Data(bytes: samples, count: Int(out.frameLength) * 2))
      } catch {
        closed = true
        full()
      }
    }

    func close() {
      lock.withLock {
        closed = true
        file.close()
      }
    }
  }
#endif
