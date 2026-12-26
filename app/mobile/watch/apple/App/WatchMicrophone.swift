// The watch's own microphone. When the system takes it away, it stays closed: only the user opens it again.

import AVFoundation
import CallKit

final class WatchMicrophone: Ear, @unchecked Sendable {
  /// Everything happens here, but the sound, which comes on a thread of the system.
  private let queue = DispatchQueue(label: "app.khairan.watch.microphone")
  private let calls = CXCallObserver()
  private var engine: AVAudioEngine?
  private var watching: [any NSObjectProtocol] = []
  private var hear: (@Sendable ([Int16]) -> Void)?
  private var lost: (@Sendable (String) -> Void)?
  private lazy var restart = Restart(on: queue)

  func open(hear: @escaping @Sendable ([Int16]) -> Void, lost: @escaping @Sendable (String) -> Void) -> String {
    queue.sync {
      stop()
      guard AVAudioApplication.shared.recordPermission == .granted else { return "denied" }
      let session = AVAudioSession.sharedInstance()
      do {
        // The watch's own, whatever headset is there. Its taps are felt while it records.
        try session.setCategory(.record, mode: .default)
        try? session.setAllowHapticsAndSystemSoundsDuringRecording(true)
        try session.setActive(true)
      } catch {
        return who
      }
      (self.hear, self.lost) = (hear, lost)
      guard (try? listen()) != nil else {
        stop()
        return "microphone"
      }
      watch()
      return "open"
    }
  }

  func close() {
    queue.sync {
      stop()
      try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
  }

  private var who: String { calls.calls.contains { !$0.hasEnded } ? "call" : "app" }

  private func listen() throws {
    let engine = AVAudioEngine()
    let input = try guarded { engine.inputNode }
    let format = try guarded { input.outputFormat(forBus: 0) }
    guard let hear, format.sampleRate > 0, format.channelCount > 0,
      let to = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: Double(rate), channels: 1, interleaved: true),
      let converter = AVAudioConverter(from: format, to: to)
    else { throw CocoaError(.featureUnsupported) }
    do {
      try guarded {
        input.installTap(onBus: 0, bufferSize: AVAudioFrameCount(format.sampleRate / 5), format: format) { sound, _ in
          let room = AVAudioFrameCount(Double(sound.frameLength) * to.sampleRate / format.sampleRate) + 64
          guard let out = AVAudioPCMBuffer(pcmFormat: to, frameCapacity: room) else { return }
          nonisolated(unsafe) var next: AVAudioPCMBuffer? = sound
          converter.convert(to: out, error: nil) { _, state in
            state.pointee = next == nil ? .noDataNow : .haveData
            defer { next = nil }
            return next
          }
          if out.frameLength > 0, let samples = out.int16ChannelData { hear(Array(UnsafeBufferPointer(start: samples[0], count: Int(out.frameLength)))) }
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
    watching.forEach(NotificationCenter.default.removeObserver)
    (watching, hear, lost) = ([], nil, nil)
    restart.cancel()
    silence()
  }

  /// Said once.
  private func lose(_ how: @escaping @Sendable (WatchMicrophone) -> String) {
    queue.async { [self] in
      guard let lost else { return }
      let why = how(self)
      stop()
      lost(why)
    }
  }

  private func watch() {
    func on(_ name: Notification.Name, _ then: @escaping @Sendable (Notification) -> Void) {
      watching.append(NotificationCenter.default.addObserver(forName: name, object: nil, queue: nil, using: then))
    }
    on(AVAudioSession.interruptionNotification) { [weak self] note in
      // Its end changes nothing: the user goes on when they want to.
      guard note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt == AVAudioSession.InterruptionType.began.rawValue else { return }
      self?.lose(\.who)
    }
    on(AVAudioSession.mediaServicesWereResetNotification) { [weak self] _ in self?.lose { _ in "microphone" } }
    on(.AVAudioEngineConfigurationChange) { [weak self] _ in self?.changed() }
  }

  /// Something of the sound changed, a headset for instance: it goes on at once, or a moment later.
  private func changed() {
    queue.async { [self] in
      guard lost != nil else { return }
      restart.begin(
        { [weak self] in
          guard let self else { return true }
          silence()
          return (try? listen()) != nil
        }, gaveUp: { [weak self] in self?.lose { _ in "microphone" } })
    }
  }
}
