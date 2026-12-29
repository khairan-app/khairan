// Microphone capture (`me` channel), straight from the HAL (`HALInputCapture`): never through AVAudioEngine and Apple's voice
// processing, which takes the microphone away from the call app (`EchoCanceller.swift`).
//
// - Default microphone changed, headset plugged in or out, sleep: the capture is started again, in less than 5 s.
// - Chosen microphone (`start.input_device`, `set_input`) absent or unplugged: the default one takes over
//   (`onDeviceMissing`), until the chosen one is in the list of devices again.

import CoreAudio
import Foundation

enum MicError: Error, CustomStringConvertible {
    case noInputDevice
    case restartFailed(String)

    var description: String {
        switch self {
        case .noInputDevice: return "aucun micro disponible"
        case let .restartFailed(why): return "redémarrage du micro impossible : \(why)"
        }
    }
}

@available(macOS 14.2, *)
final class MicCapture {
    typealias SampleHandler = (_ samples: [Float], _ sampleRate: Double) -> Void

    /// Appelé après plusieurs échecs de redémarrage (la capture réessaie toutes les 5 s).
    var onPersistentFailure: ((Error) -> Void)?
    /// Appelé quand le micro est reparti après une interruption.
    var onRecovered: (() -> Void)?
    /// Appelé (une fois par absence) quand le micro demandé est introuvable, au démarrage, après
    /// `setInputDevice` ou quand il est débranché : la capture se replie sur le micro par défaut.
    /// Argument : l'UID demandé. À fixer avant `start()`.
    var onDeviceMissing: ((String) -> Void)?

    private let onSamples: SampleHandler
    private let queue = DispatchQueue(label: "khairan.audio.mic.control")
    private var capture: HALInputCapture?
    private var defaultInputListener: HALPropertyListener?
    private var devicesListener: HALPropertyListener?
    private var pendingRestart: DispatchWorkItem?
    private var restartAttempts = 0
    private var wantsRunning = false

    // Choix du micro (tout sur `queue`).
    /// UID demandé (`start.input_device` / `set_input`) ; nil = micro par défaut du système.
    private var requestedUID: String?
    /// Vrai quand le micro demandé est absent et que le micro par défaut le remplace.
    private var usingFallback = false
    /// `onDeviceMissing` déjà appelé pour l'absence en cours.
    private var missingReported = false

    /// Délais successifs entre deux tentatives (total < 5 s avant de signaler l'échec).
    private static let retryDelays: [TimeInterval] = [0.3, 0.7, 1.5, 2.0]

    /// Tests only: replaces the engine start (run on `queue`), so a failed or recovered start
    /// can be simulated without audio hardware.
    private let startEngineForTesting: (() throws -> Void)?

    /// `inputDevice` : UID du micro à utiliser (nil = micro par défaut, en suivant ses changements).
    init(inputDevice: String? = nil,
         startEngineForTesting: (() throws -> Void)? = nil,
         onSamples: @escaping SampleHandler)
    {
        self.requestedUID = Self.normalized(inputDevice)
        self.startEngineForTesting = startEngineForTesting
        self.onSamples = onSamples
    }

    // Pas de `stop()` dans deinit : il fait un `queue.sync` qui bloquerait si la dernière
    // référence était relâchée depuis `queue`. Le moteur s'arrête avec sa libération ;
    // les propriétaires appellent `stop()` explicitement.

    /// If the engine cannot start, the error is thrown but the capture keeps following device
    /// changes: the owner may keep the object and retry (`restartNow`), and a later default
    /// input or device list change restarts it. Call `stop()` to give up.
    func start() throws {
        try queue.sync {
            wantsRunning = true
            // Listeners first, whatever the outcome of the first start: a microphone that starts
            // on a retry must still follow later changes. Their handlers run on `queue`, so not
            // before this block returns, and they check `wantsRunning`.
            if defaultInputListener == nil {
                defaultInputListener = HALPropertyListener(
                    selector: kAudioHardwarePropertyDefaultInputDevice, queue: queue
                ) { [weak self] in
                    self?.defaultInputChanged()
                }
            }
            if devicesListener == nil {
                devicesListener = HALPropertyListener(
                    selector: kAudioHardwarePropertyDevices, queue: queue
                ) { [weak self] in
                    self?.deviceListChanged()
                }
            }
            try startEngine()
        }
    }

    /// Tests only: both HAL listeners (default input, device list) are registered.
    var followsDeviceChanges: Bool {
        queue.sync { defaultInputListener != nil && devicesListener != nil }
    }

    func stop() {
        queue.sync {
            wantsRunning = false
            pendingRestart?.cancel()
            pendingRestart = nil
            defaultInputListener = nil
            devicesListener = nil
            teardownEngine()
        }
    }

    /// Redémarrage forcé (réveil de veille).
    func restartNow(reason: String) {
        scheduleRestart(reason: reason, delay: 0.5)
    }

    /// Change de micro pendant la capture (`set_input`) : seul le moteur micro redémarre.
    /// nil = micro par défaut du système.
    func setInputDevice(_ uid: String?) {
        queue.async { [weak self] in
            guard let self else { return }
            let wanted = Self.normalized(uid)
            let label = wanted.map { "« \($0) »" } ?? "micro par défaut"
            if wanted == self.requestedUID, !self.usingFallback, self.capture != nil {
                Log.info("micro : \(label) déjà utilisé")
                return
            }
            self.requestedUID = wanted
            self.usingFallback = false
            self.missingReported = false
            self.restartAttempts = 0
            self.scheduleRestart(reason: "changement de micro (\(label))", delay: 0.05)
        }
    }

    // MARK: Choix du périphérique (sur `queue`)

    /// Périphérique à ouvrir : le micro demandé s'il est présent, sinon nil (micro par défaut).
    /// Signale l'absence une fois par épisode et note le retour du micro.
    private func resolveDevice() -> AudioDeviceID? {
        guard let uid = requestedUID else {
            usingFallback = false
            return nil
        }
        if let id = AudioDevices.inputDeviceID(forUID: uid) {
            if usingFallback || missingReported { Log.info("micro « \(uid) » de nouveau disponible : repris") }
            usingFallback = false
            missingReported = false
            return id
        }
        usingFallback = true
        if !missingReported {
            missingReported = true
            Log.warn("micro « \(uid) » introuvable : repli sur le micro par défaut")
            onDeviceMissing?(uid)
        }
        return nil
    }

    /// Le micro par défaut a changé : ne concerne que le mode « micro par défaut » (ou le repli).
    private func defaultInputChanged() {
        guard wantsRunning, requestedUID == nil || usingFallback else { return }
        scheduleRestart(reason: "micro par défaut modifié", delay: 0.3)
    }

    /// Liste des périphériques modifiée : micro demandé débranché ou rebranché ?
    /// (La création de l'agrégat privé du tap modifie aussi la liste : sans effet ici.)
    /// À VÉRIFIER (S1-ter) : des AirPods qui réapparaissent exposent-ils leurs canaux d'entrée dès
    /// cette notification ? Sinon la reprise attend le changement suivant (liste ou configuration).
    private func deviceListChanged() {
        guard wantsRunning, let uid = requestedUID else { return }
        let present = AudioDevices.inputDeviceID(forUID: uid) != nil
        if present, usingFallback {
            scheduleRestart(reason: "micro « \(uid) » rebranché", delay: 0.5)
        } else if !present, !usingFallback {
            scheduleRestart(reason: "micro « \(uid) » débranché", delay: 0.3)
        }
    }

    // MARK: Capture

    /// À appeler sur `queue`.
    private func startEngine() throws {
        teardownEngine()
        if let startEngineForTesting {
            try startEngineForTesting()
            return
        }
        guard let device = resolveDevice() ?? AudioDevices.defaultInputDeviceID() else { throw MicError.noInputDevice }
        let capture = HALInputCapture(device: device, onSamples: onSamples)
        try capture.start()
        self.capture = capture
        Log.info("micro démarré : \(AudioDevices.describe(device)), \(Int(capture.rate)) Hz, \(capture.channelCount) canaux")
    }

    private func teardownEngine() {
        capture?.stop()
        capture = nil
    }

    // MARK: Redémarrage

    private func scheduleRestart(reason: String, delay: TimeInterval) {
        queue.async { [weak self] in
            guard let self, self.wantsRunning else { return }
            if self.restartAttempts == 0 { Log.info("micro : \(reason), redémarrage") }
            self.pendingRestart?.cancel()
            let item = DispatchWorkItem { [weak self] in self?.attemptRestart() }
            self.pendingRestart = item
            self.queue.asyncAfter(deadline: .now() + delay, execute: item)
        }
    }

    private func attemptRestart() {
        guard wantsRunning else { return }
        do {
            try startEngine()
            if restartAttempts > 0 { Log.info("micro reparti après \(restartAttempts) nouvel(s) essai(s)") }
            restartAttempts = 0
            onRecovered?()
        } catch {
            restartAttempts += 1
            Log.warn("micro : tentative \(restartAttempts) échouée (\(error))")
            if restartAttempts == Self.retryDelays.count {
                onPersistentFailure?(MicError.restartFailed("\(error)"))
            }
            let delay = restartAttempts <= Self.retryDelays.count
                ? Self.retryDelays[restartAttempts - 1]
                : 5.0
            let item = DispatchWorkItem { [weak self] in self?.attemptRestart() }
            pendingRestart = item
            queue.asyncAfter(deadline: .now() + delay, execute: item)
        }
    }

    /// UID nettoyé ; vide = nil (micro par défaut).
    private static func normalized(_ uid: String?) -> String? {
        guard let uid = uid?.trimmingCharacters(in: .whitespacesAndNewlines), !uid.isEmpty else { return nil }
        return uid
    }
}

// MARK: - Enregistrement ponctuel (test du mot d'appel hors réunion)

@available(macOS 14.2, *)
enum MicRecorder {
    /// Enregistre `seconds` secondes de micro, rééchantillonnées en 16 kHz mono.
    /// `inputDevice` : UID du micro (nil = micro par défaut ; repli silencieux s'il est absent).
    static func record(seconds: Double, inputDevice: String? = nil) async throws -> [Float] {
        let resampler = Resampler()
        let lock = NSLock()
        var collected: [Float] = []
        let mic = MicCapture(inputDevice: inputDevice) { samples, rate in
            let out = resampler.process(samples, sampleRate: rate)
            lock.lock()
            collected += out
            lock.unlock()
        }
        do {
            try mic.start()
        } catch {
            // `start()` keeps following device changes after a failure: nobody retries here.
            mic.stop()
            throw error
        }
        try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000))
        mic.stop()
        lock.lock()
        defer { lock.unlock() }
        return collected
    }
}
