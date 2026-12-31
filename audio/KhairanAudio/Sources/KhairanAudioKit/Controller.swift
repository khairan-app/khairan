// Contrôleur du mode protocole : reçoit les commandes, pilote la session de capture,
// relaie la surveillance des apps de visio (`watch` → `call`), les permissions, les
// périphériques audio (`devices`, `set_input`) et le signal sonore (`play`).

import CoreAudio
import Foundation

@available(macOS 14.2, *)
actor Controller {
    private let output: Output
    private let models: SpeechModels
    private let permissions = PermissionsTracker()
    private let microphone: MicrophoneAuthorization
    private let monitor = CallMonitor()
    private let deviceWatcher = AudioDeviceWatcher()
    private let feedback = FeedbackPlayer()
    private var session: CaptureSession?
    /// Watches the double-press shortcuts of the `hotkeys` command (listen-only event tap).
    private lazy var hotkeyMonitor = HotkeyMonitor(send: { [output] in output.send($0) })
    /// Micro coupé dans Khairan : appliqué aussi à la capture suivante.
    private var micMuted = false
    /// Capture drain owns the WAV files until their final headers are written and
    /// the files close. Post-processing and the stopped acknowledgement wait for it.
    private var pendingStop: Task<Void, Never>?
    /// Micro choisi (`start.input_device` ou `set_input`), conservé d'une capture à l'autre.
    private var inputSelection: DeviceSelection = .systemDefault
    /// `start.apps` de la session en cours (vide = toutes les apps surveillées).
    private var captureRequest: [String] = []
    /// `start.language` of the running capture: the wake-word test transcribes with it.
    private var captureLanguage: String?
    private var shuttingDown = false
    /// The file being transcribed (`transcribe_file`), if any: one at a time.
    private var fileJob: (requestId: String, cancel: CancelFlag)?
    /// Records the microphone for a wake-word test outside a capture: seconds, microphone UID
    /// (nil = system default). Replaced in tests.
    private let recordMic: (Double, String?) async throws -> [Float]
    /// Starts a microphone stream for a dictation outside a capture. Replaced in tests.
    private let makeDictationStream: (String?, Output) throws -> DictationStream
    /// How long the live recognizer stays warm after a dictation outside a capture.
    private let dictationIdleDelay: TimeInterval
    /// Active dictation (at most one at a time: recording or transcribing).
    private var activeDictation: ActiveDictation?
    /// Id of a dictation currently waiting for `microphone.request()` before recording starts.
    private var pendingDictationId: String?
    /// The last dictation started for the cursor, and what its release found in front.
    private var cursorDictationId: String?
    private var releaseTarget: (id: String, target: InsertionTarget?)?
    /// The insertion running, at most one.
    private var insertion: (id: String, cancel: CancelFlag, task: Task<Void, Never>)?
    private let makeInserter: @MainActor () -> TextInserter
    private var inserter: TextInserter?
    /// Cancellable timer that unloads the live recognizer after `dictationIdleDelay` of idle time.
    private var dictationIdleUnload: Task<Void, Never>?
    /// Program and arguments that run a post-meeting job (`diarize`, `retranscribe`,
    /// `transcribe_file`) in a child process (`JobProcess`); nil runs them in this process (job
    /// process itself, tests).
    private let jobProgram: (URL, [String])?
    /// The job processes running, stopped with the sidecar.
    private var jobProcesses: [ObjectIdentifier: JobProcess] = [:]
    /// The job process of the file being transcribed, which `cancel_file` reaches.
    private var fileProcess: JobProcess?

    private struct ActiveDictation {
        enum Source {
            case capture(CaptureSession)
            case standalone(DictationStream)
            case transcribing(CancelFlag)
        }

        let id: String
        let language: String?
        let vocabulary: [String]
        var source: Source
    }

    init(output: Output, backend: SpeechBackend = FluidAudioBackend(),
         microphone: MicrophoneAuthorization = .system,
         recordMic: @escaping (Double, String?) async throws -> [Float] = { seconds, device in
             try await MicRecorder.record(seconds: seconds, inputDevice: device)
         },
         makeDictationStream: @escaping (String?, Output) throws -> DictationStream = { device, output in
             try LiveDictationStream(inputDevice: device, output: output)
         },
         dictationIdleDelay: TimeInterval = DictationLimits.idleUnloadSeconds,
         jobProgram: (URL, [String])? = nil,
         makeInserter: @escaping @MainActor () -> TextInserter = { TextInserter.mac() })
    {
        self.output = output
        self.models = SpeechModels(backend: backend)
        self.microphone = microphone
        self.recordMic = recordMic
        self.makeDictationStream = makeDictationStream
        self.dictationIdleDelay = dictationIdleDelay
        self.jobProgram = jobProgram
        self.makeInserter = makeInserter
    }

    /// Démarrage : `ready`, `permissions`, `devices`, surveillance des apps et des
    /// périphériques, préchargement des modèles.
    func boot() async {
        output.send(.ready(version: SidecarInfo.version, asr: models.asrName))
        output.send(.permissions(permissions.snapshot()))

        // Le micro ne peut pas être ajouté à la main dans Réglages → Confidentialité : macOS
        // n'y inscrit une app qu'après une demande. On la fait dès le lancement (invite au nom
        // de Khairan.app, processus responsable), sans attendre la première écoute.
        let tracker = permissions
        let out = output
        Task {
            if PermissionsTracker.microphoneStatus() == .unknown {
                _ = await PermissionsTracker.requestMicrophoneIfNeeded()
                out.send(.permissions(tracker.snapshot()))
            }
        }

        let output = self.output
        // Périphériques : liste après `ready`, puis à chaque changement (anti-rebond ≈ 300 ms).
        deviceWatcher.onChange = { list in output.send(.devices(list)) }
        deviceWatcher.start()
        output.send(.devices(deviceWatcher.current()))

        await models.setRecognizerFailureHandler { error in
            output.send(.error(code: .modelMissing,
                               message: "Modèle de transcription indisponible : \(error). Vérifiez la connexion à Internet (le modèle se télécharge au démarrage de l'écoute) ou lancez `khairan doctor`.",
                               recoverable: false))
        }

        monitor.onCallChange = { app, active, title in
            output.send(.call(active: active, app: app.id, title: title))
        }
        monitor.onSnapshot = { [weak self] snapshot in
            Task { await self?.snapshotChanged(snapshot) }
        }
        monitor.start()

        // Modèles chargés au premier `start` (RAM au repos minimale, objectif < 120 Mo) ;
        // KHAIRAN_PRELOAD_MODELS=1 les charge dès le lancement (première phrase plus rapide).
        if (ProcessInfo.processInfo.environment["KHAIRAN_PRELOAD_MODELS"] ?? ProcessInfo.processInfo.environment["STENO_PRELOAD_MODELS"]) == "1" {
            await models.preload()
        }
        Log.info("prêt (khairan-audio \(SidecarInfo.version), ASR \(models.asrName))")
    }

    // MARK: Commandes

    func handle(line: String) async {
        switch CommandParser.parse(line) {
        case let .success(command):
            if let jobProgram, !shuttingDown, let failure = Self.jobFailure(command) {
                startJobProcess(command, line: line, program: jobProgram, failure: failure)
            } else {
                await handle(command)
            }
        case let .failure(error):
            Log.warn("commande rejetée : \(error.message)")
            output.send(.error(code: .badCommand, message: error.message, recoverable: true))
        }
    }

    func handle(_ command: Command) async {
        guard !shuttingDown else { return }
        switch command {
        case let .watch(apps):
            // Le relevé fait aussitôt par le moniteur met à jour le tap si une capture tourne.
            monitor.setApps(apps)
            Log.info("apps surveillées : \(apps.isEmpty ? "aucune" : apps.map(\.id).joined(separator: ", "))")

        case let .hotkeys(bindings):
            hotkeyMonitor.update(bindings)
            Log.info("hotkeys: \(bindings.count) binding(s)")

        case let .start(options):
            await start(options)

        case let .setInput(selection):
            inputSelection = selection
            if let s = session {
                Log.info("set_input : micro \(selection.label)")
                s.setInputDevice(selection.uid)
            } else {
                Log.info("set_input hors capture : micro \(selection.label) mémorisé pour le prochain start")
            }

        case .devices:
            output.send(.devices(deviceWatcher.current()))

        case let .play(sound, device):
            // Asynchrone : la boucle de commandes n'attend pas la fin du son.
            feedback.play(sound, deviceUID: device.uid)

        case .stop:
            await stop()

        case let .aside(on):
            session?.setAside(on)
            Log.info("aparté \(on ? "activé" : "désactivé")")

        case .pause:
            guard let s = session else { return }
            s.setPaused(true)
            Log.info("écoute en pause")
            output.send(.state(.paused))

        case .resume:
            guard let s = session else { return }
            s.setPaused(false)
            Log.info("écoute reprise")
            output.send(.state(.listening))

        case let .mute(on):
            micMuted = on
            session?.setMicMuted(on)
            Log.info("micro \(on ? "coupé" : "rétabli") dans Khairan")

        case let .wakeTest(seconds, language):
            // En tâche séparée : la boucle de commandes reste disponible pendant l'enregistrement.
            Task { await self.runWakeTest(seconds: seconds, language: language) }

        case let .insertText(id, text, mode):
            await insertText(id: id, text: text, mode: mode)

        case let .dictateStart(id, language, vocabulary, insert):
            await startDictation(id: id, language: language, vocabulary: vocabulary, insert: insert)

        case let .dictateStop(id):
            stopDictation(id: id)
            await rememberRelease(id: id)

        case let .dictateCancel(id):
            cancelDictation(id: id)

        case let .diarize(meetingId, audioDir, file, voiceprints):
            Task { await self.diarize(meetingId: meetingId, audioDir: audioDir, file: file, voiceprints: voiceprints) }

        case let .retranscribe(meetingId, audioDir, language, vocabulary, items):
            Task {
                await self.retranscribe(meetingId: meetingId, audioDir: audioDir, language: language,
                                        vocabulary: vocabulary, items: items)
            }

        case let .transcribeFile(request):
            guard fileJob == nil else {
                output.send(.error(code: .fileFailed,
                                   message: "Transcription du fichier impossible : un autre fichier est en cours.",
                                   recoverable: true))
                return
            }
            let cancel = CancelFlag()
            fileJob = (request.requestId, cancel)
            Task { await self.transcribeFile(request, cancel: cancel) }

        case let .cancelFile(requestId):
            if let job = fileJob, job.requestId == requestId {
                Log.info("file transcription cancelled")
                job.cancel.cancel()
                fileProcess?.send(Self.cancelLine(requestId))
            } else {
                // Nothing running under that id (already over): the core still gets its answer.
                output.send(.error(code: .fileCancelled, message: FileImportError.cancelled.description, recoverable: true))
            }

        case .permissions:
            output.send(.permissions(permissions.snapshot()))
            // The Accessibility permission may have just been granted.
            hotkeyMonitor.retryIfNeeded()

        case let .calendarEvents(from, to):
            let start = from ?? Date()
            let end = to ?? start.addingTimeInterval(7 * 24 * 3600)
            output.send(.calendar(events: CalendarReader.events(from: start, to: end)))

        case let .requestPermission(kind):
            let tracker = permissions
            let out = output
            Task {
                await tracker.request(kind)
                out.send(.permissions(tracker.snapshot()))
                self.hotkeyMonitor.retryIfNeeded()
            }

        case .shutdown:
            await shutdown(reason: "commande shutdown")
        }
    }

    private func start(_ options: StartOptions) async {
        if session != nil {
            Log.warn("start reçu alors que la capture tourne déjà : ignoré (sauf input_device)")
            if let selection = options.inputDevice, selection != inputSelection {
                await handle(.setInput(selection))
            }
            output.send(.state(.listening))
            return
        }
        cancelDictationIdleUnload()
        await models.retryIfFailed()
        await models.preload()
        // `input_device` absent : on garde le choix mémorisé (`set_input` hors capture).
        if let selection = options.inputDevice { inputSelection = selection }
        let config = CaptureSession.Config(
            vocabulary: options.vocabulary,
            silenceMs: options.silenceMs,
            keepAudio: options.keepAudio,
            audioDir: options.audioDir.map { URL(fileURLWithPath: $0, isDirectory: true) },
            inputDevice: inputSelection.uid,
            room: options.room,
            language: options.language
        )
        let s = CaptureSession(config: config, output: output, permissions: permissions, models: models)
        session = s
        captureRequest = options.apps
        captureLanguage = options.language
        // Relevé frais : le dernier relevé du minuteur peut dater de 2 s ou précéder un `watch`.
        let snapshot = monitor.scanNow()
        let selection = CaptureAppSelection.resolve(requested: captureRequest, watched: snapshot.apps.map(\.app))
        if !selection.unknown.isEmpty {
            Log.warn("start.apps : app(s) non surveillée(s) ignorée(s) : \(selection.unknown.joined(separator: ", "))")
        }
        s.setMicMuted(micMuted)
        let micPermission = microphone.status()
        // Acknowledge the new session before its audio callbacks can emit segments.
        output.send(.state(.listening))
        s.start(tapSource: tapSource(for: snapshot), micPermission: micPermission)
        if micPermission == .unknown {
            // The macOS prompt waits for the user, maybe behind other windows: the command loop
            // must not wait with it, or stop, pause, aside and shutdown would all queue up behind
            // it. The rest of the capture runs meanwhile; the microphone starts with the answer.
            Log.info("microphone access not answered yet: capture started without the microphone until the macOS prompt is answered")
            let request = microphone.request
            Task { [weak self, weak s] in
                let answer = await request()
                guard let s else { return }
                await self?.microphoneAnswered(answer, for: s)
            }
        }
        Log.info("capture démarrée (micro \(inputSelection.label), \(options.room ? "présentiel" : "apps " + selection.apps.map(\.id).joined(separator: ", ")), silence \(options.silenceMs) ms, vocabulaire \(options.vocabulary.count) mots, audio \(options.keepAudio ? "conservé" : "non conservé"))")
    }

    /// Starts the microphone of `s` once the user has answered the prompt, if `s` is still the
    /// running capture (a capture stopped meanwhile starts nothing and reports nothing).
    private func microphoneAnswered(_ answer: PermissionValue, for s: CaptureSession) {
        guard session === s, !shuttingDown else {
            Log.info("microphone access answered (\(answer.rawValue)) after the capture stopped: nothing to start")
            return
        }
        Log.info("microphone access answered (\(answer.rawValue))")
        // The microphone chosen meanwhile (`set_input`) wins over the one of `start`.
        s.startMic(permission: answer, inputDevice: inputSelection.uid)
    }

    private func stop() async {
        guard let s = session else {
            output.send(.state(.stopped))
            return
        }
        // If a dictation is recording on this capture session, finish collecting its samples and
        // hand them off to transcription BEFORE tearing down the capture session.
        if let active = activeDictation, case let .capture(captured) = active.source, captured === s {
            stopDictation(id: active.id)
        }
        session = nil
        let stopping = Task { await s.stop() }
        pendingStop = stopping
        // Stopped is a drain boundary. The core bounds the wait and replaces a
        // stalled process instead of allowing its segments into the next meeting.
        await stopping.value
        Log.info("capture stopped")
        output.send(.state(.stopped))
        // Retour au niveau de repos (modèles rechargés au prochain `start`), mais jamais pendant
        // que les derniers énoncés sont encore transcrits ou qu'une dictée garde le modèle prêt.
        Task { [weak self] in
            await stopping.value
            await self?.unloadIfIdle()
        }
    }

    private func unloadIfIdle() async {
        guard session == nil, activeDictation == nil, pendingDictationId == nil, dictationIdleUnload == nil else { return }
        await models.unload()
    }

    // MARK: Dictation

    private func startDictation(id: String, language: String?, vocabulary: [String], insert: Bool) async {
        guard activeDictation == nil, pendingDictationId == nil else {
            output.send(.error(code: .dictateFailed, message: "Une dictée est déjà en cours.", recoverable: true))
            return
        }
        cursorDictationId = insert ? id : nil
        releaseTarget = nil
        cancelDictationIdleUnload()
        await models.retryIfFailed()
        await models.preload()

        if let s = session {
            attachDictation(to: s, id: id, language: language, vocabulary: vocabulary)
            return
        }

        let permission = microphone.status()
        if permission == .unknown {
            // The macOS prompt waits for the user, maybe behind other windows: the command loop
            // must not wait with it, or cancel, stop, start and shutdown would all queue up behind
            // it (as for `start`). The dictation records once the answer comes, unless it was
            // stopped or cancelled meanwhile.
            pendingDictationId = id
            let request = microphone.request
            Task { [weak self] in
                let answer = await request()
                await self?.dictationMicrophoneAnswered(answer, id: id, language: language, vocabulary: vocabulary)
            }
            return
        }
        recordDictation(id: id, language: language, vocabulary: vocabulary, permission: permission)
    }

    /// The user answered the microphone prompt of the dictation `id`.
    private func dictationMicrophoneAnswered(_ answer: PermissionValue, id: String, language: String?, vocabulary: [String]) {
        // Could have been stopped, cancelled or shut down while waiting for the prompt.
        guard pendingDictationId == id, !shuttingDown else { return }
        pendingDictationId = nil
        recordDictation(id: id, language: language, vocabulary: vocabulary, permission: answer)
    }

    /// Starts recording the dictation `id` once the microphone permission is known: on the
    /// capture's microphone if a capture runs, otherwise on a microphone stream of its own.
    private func recordDictation(id: String, language: String?, vocabulary: [String], permission: PermissionValue) {
        guard permission != .denied else {
            output.send(.permissions(permissions.snapshot()))
            output.send(.error(code: .dictateFailed, message: "Accès au micro refusé : dictée impossible.", recoverable: false))
            scheduleDictationIdleUnloadIfIdle()
            return
        }

        // A capture may have started while waiting for permission: attach to it if so.
        if let s = session {
            attachDictation(to: s, id: id, language: language, vocabulary: vocabulary)
            return
        }

        do {
            let stream = try makeDictationStream(inputSelection.uid, output)
            activeDictation = ActiveDictation(
                id: id,
                language: language,
                vocabulary: vocabulary,
                source: .standalone(stream)
            )
            output.send(.dictation(id: id, state: .recording))
            Log.info("dictation \(id) started (standalone microphone)")
        } catch {
            output.send(.error(code: .dictateFailed, message: "Micro indisponible pour la dictée : \(error)", recoverable: true))
            scheduleDictationIdleUnloadIfIdle()
        }
    }

    private func attachDictation(to s: CaptureSession, id: String, language: String?, vocabulary: [String]) {
        s.startDictation(maxSamples: DictationLimits.maxSamples)
        activeDictation = ActiveDictation(
            id: id,
            language: language ?? captureLanguage,
            vocabulary: vocabulary,
            source: .capture(s)
        )
        output.send(.dictation(id: id, state: .recording))
        Log.info("dictation \(id) started on capture microphone")
    }

    private func stopDictation(id: String) {
        if pendingDictationId == id {
            // Stopped before the microphone prompt returned: nothing recorded.
            pendingDictationId = nil
            output.send(.dictationDone(id: id, text: ""))
            scheduleDictationIdleUnloadIfIdle()
            return
        }
        guard var active = activeDictation, active.id == id else { return }
        let samples: [Float]
        switch active.source {
        case let .capture(s):
            samples = s.finishDictation()
        case let .standalone(stream):
            samples = stream.stop()
        case .transcribing:
            return
        }
        let cancel = CancelFlag()
        active.source = .transcribing(cancel)
        activeDictation = active
        output.send(.dictation(id: id, state: .transcribing))

        let language = active.language
        let vocabulary = active.vocabulary
        Task { await self.finishDictationTranscription(id: id, samples: samples, language: language, vocabulary: vocabulary, cancel: cancel) }
    }

    /// `dictate_stop` of a dictation for the cursor: what is in front now is what its text is
    /// meant for. A capture that ends a dictation by itself is no release: nothing is kept.
    private func rememberRelease(id: String) async {
        guard cursorDictationId == id else { return }
        cursorDictationId = nil
        releaseTarget = (id, await textInserter().target())
    }

    private func textInserter() async -> TextInserter {
        if let inserter { return inserter }
        let made = await makeInserter()
        let kept = inserter ?? made
        inserter = kept
        return kept
    }

    /// Puts the text of dictation `id` where its release found the cursor, once, and answers
    /// with the outcome. Apart from the command loop, so that `dictate_cancel` can stop it.
    private func insertText(id: String, text: String, mode: InsertMode?) async {
        guard let release = releaseTarget, release.id == id, insertion == nil, let mode else {
            output.send(.inserted(id: id, outcome: .failed))
            Log.warn("dictation \(id) not inserted: nothing expects it")
            return
        }
        releaseTarget = nil
        let inserter = await textInserter()
        let cancel = CancelFlag()
        let task = Task {
            let outcome = await inserter.insert(text, mode: mode, target: release.target, cancel: cancel)
            self.inserted(id: id, outcome: outcome, count: text.count)
        }
        insertion = (id, cancel, task)
    }

    private func inserted(id: String, outcome: InsertOutcome, count: Int) {
        insertion = nil
        output.send(.inserted(id: id, outcome: outcome))
        Log.info("dictation \(id) inserted: \(outcome.rawValue) (\(count) chars)")
    }

    private func cancelDictation(id: String) {
        if insertion?.id == id { insertion?.cancel.cancel() }
        if releaseTarget?.id == id { releaseTarget = nil }
        if pendingDictationId == id {
            pendingDictationId = nil
            scheduleDictationIdleUnloadIfIdle()
            return
        }
        guard let active = activeDictation, active.id == id else { return }
        activeDictation = nil
        switch active.source {
        case let .capture(s):
            s.cancelDictation()
        case let .standalone(stream):
            stream.cancel()
        case let .transcribing(cancel):
            cancel.cancel()
        }
        Log.info("dictation \(id) cancelled")
        scheduleDictationIdleUnloadIfIdle()
    }

    private func finishDictationTranscription(id: String, samples: [Float], language: String?, vocabulary: [String], cancel: CancelFlag) async {
        do {
            let text = try await DictationTranscriber.transcribe(
                samples: samples,
                language: language,
                vocabulary: vocabulary,
                models: models,
                cancel: cancel
            )
            guard !cancel.isCancelled, !shuttingDown else { return }
            if activeDictation?.id == id { activeDictation = nil }
            output.send(.dictationDone(id: id, text: text))
            Log.info("dictation \(id) transcribed (\(text.count) chars)")
        } catch DictationError.cancelled {
            if activeDictation?.id == id { activeDictation = nil }
        } catch {
            if activeDictation?.id == id { activeDictation = nil }
            guard !cancel.isCancelled, !shuttingDown else { return }
            output.send(.error(code: .dictateFailed, message: "Transcription de la dictée impossible : \(error)", recoverable: true))
        }
        scheduleDictationIdleUnloadIfIdle()
    }

    private func cancelDictationIdleUnload() {
        dictationIdleUnload?.cancel()
        dictationIdleUnload = nil
    }

    /// Keeps the live recognizer warm for `dictationIdleDelay` (5 minutes) after a dictation outside
    /// a capture so back-to-back dictations stay instant without holding RAM indefinitely.
    private func scheduleDictationIdleUnloadIfIdle() {
        guard session == nil, activeDictation == nil, pendingDictationId == nil, !shuttingDown else { return }
        cancelDictationIdleUnload()
        let delay = dictationIdleDelay
        dictationIdleUnload = Task { [weak self] in
            if delay > 0 {
                try? await Task.sleep(nanoseconds: UInt64(delay * 1_000_000_000))
            }
            guard !Task.isCancelled else { return }
            await self?.fireDictationIdleUnload()
        }
    }

    private func fireDictationIdleUnload() async {
        dictationIdleUnload = nil
        await unloadIfIdle()
    }

    /// A test from Settings outside any capture frees the transcription model afterwards, as the
    /// end of a capture does: the idle sidecar must not keep it in memory. A capture started
    /// during the test keeps it (`unloadIfIdle` checks).
    private func runWakeTest(seconds: Double, language: String?) async {
        let outsideCapture = session == nil
        await wakeTest(seconds: seconds, language: language)
        if outsideCapture {
            await unloadIfIdle()
        }
    }

    /// `language`: the hint of the command, for a test outside a capture; during a capture, the
    /// test transcribes like the live pipeline, with the language of `start`.
    private func wakeTest(seconds: Double, language: String?) async {
        let samples: [Float]
        var hint = language
        if let s = session {
            hint = captureLanguage ?? language
            samples = await s.recordMic(seconds: seconds)
        } else {
            let mic = await microphone.request()
            guard mic != .denied else {
                output.send(.error(code: .wakeTestFailed, message: "Accès au micro refusé : test impossible.", recoverable: false))
                return
            }
            do {
                samples = try await recordMic(seconds, inputSelection.uid)
            } catch {
                output.send(.error(code: .wakeTestFailed, message: "Micro indisponible pour le test : \(error)", recoverable: true))
                return
            }
        }
        guard let recognizer = await models.recognizer() else {
            // `model_missing` is reported once per load failure; the test still needs its own answer.
            output.send(.error(code: .wakeTestFailed,
                               message: "Transcription du test impossible : modèle de transcription indisponible",
                               recoverable: true))
            return
        }
        do {
            // Transcription brute, sans correction par le vocabulaire (c'est ce qu'on teste), avec
            // l'indice de langue du direct : sans lui, Parakeet applique le filtre français.
            let text = try await recognizer.transcribeDetailed(samples, language: hint).text
            output.send(.wakeTest(text: text.trimmingCharacters(in: .whitespacesAndNewlines)))
        } catch {
            output.send(.error(code: .wakeTestFailed, message: "Transcription du test impossible : \(error)", recoverable: true))
        }
    }

    private func diarize(meetingId: String, audioDir: String, file: String, voiceprints: Bool) async {
        // `them.wav` n'est lisible qu'une fois la capture complètement arrêtée.
        if let pendingStop {
            await pendingStop.value
        }
        let url: URL
        do {
            url = try diarizationInput(audioDir: audioDir, file: file)
        } catch {
            output.send(.error(code: .diarizeFailed, message: "Diarisation impossible : \(error)", recoverable: true))
            return
        }
        let diarizer: SpeakerDiarizer
        do {
            // No capture running: the live models go before the diarizer comes in.
            diarizer = try await models.diarizer(captureRunning: session != nil)
        } catch {
            Log.error("modèles de diarisation : \(error)")
            output.send(.error(code: .diarizeFailed, message: "Modèles de diarisation indisponibles : \(error)", recoverable: true))
            return
        }
        do {
            let found = try await runDiarization(fileURL: url, diarizer: diarizer, voiceprints: voiceprints)
            output.send(.diarization(meetingId: meetingId, turns: found.turns, voiceprints: found.voiceprints))
        } catch SpeakerDiarizerError.noSpeech {
            // Personne n'a parlé côté appel (test seul, micro coupé…) : rien à attribuer.
            Log.info("diarisation : aucune voix dans \(file)")
            output.send(.diarization(meetingId: meetingId, turns: []))
        } catch {
            Log.error("diarisation : \(error)")
            output.send(.error(code: .diarizeFailed, message: "Diarisation impossible : \(error)", recoverable: true))
        }
        // Whatever the outcome, failures included: the diarization models (~350 MB) must not
        // stay in memory until the next diarization.
        await models.releaseDiarizer()
    }

    private func retranscribe(meetingId: String, audioDir: String, language: String,
                              vocabulary: [String], items: [RetranscribeItem]) async {
        // Les fichiers ne sont complets qu'une fois la capture arrêtée.
        if let pendingStop {
            await pendingStop.value
        }
        let recognizer: FinalRecognizer
        do {
            // No capture running: the live models go before the ~1 GB retranscription model
            // comes in, without waiting for the deferred unload of `stop()`.
            recognizer = try await models.finalRecognizer(language: language, captureRunning: session != nil)
        } catch {
            Log.error("modèle de retranscription : \(error)")
            output.send(.error(code: .retranscribeFailed, message: "Retranscription impossible : \(error)", recoverable: true))
            return
        }
        let result = await Retranscriber.run(
            items: items,
            audioDir: URL(fileURLWithPath: audioDir, isDirectory: true),
            recognizer: recognizer,
            corrector: VocabularyCorrector(vocabulary: vocabulary),
            language: language
        )
        output.send(.retranscription(meetingId: meetingId, items: result))
    }

    // MARK: Job processes

    /// The error sent when the job process of `command` ends without answering; nil for a
    /// command that is not a post-meeting job.
    static func jobFailure(_ command: Command) -> (code: ErrorCode, message: String)? {
        let why = "le processus de travail s'est arrêté sans répondre"
        switch command {
        case .diarize: return (.diarizeFailed, "Diarisation impossible : \(why)")
        case .retranscribe: return (.retranscribeFailed, "Retranscription impossible : \(why)")
        case .transcribeFile: return (.fileFailed, FileImportError.failed(why).description)
        default: return nil
        }
    }

    static func cancelLine(_ requestId: String) -> String {
        let object = ["cmd": "cancel_file", "request_id": requestId]
        guard let data = try? JSONSerialization.data(withJSONObject: object) else { return "" }
        return String(decoding: data, as: UTF8.self)
    }

    /// Runs a post-meeting job in a child process (`JobProcess`), so that its memory goes back to
    /// the system once it ends. Same rules as in this process: one file at a time, the capture's
    /// files complete before they are read, the live models gone before the job's come in.
    private func startJobProcess(_ command: Command, line: String, program: (URL, [String]),
                                 failure: (code: ErrorCode, message: String)) {
        var request: FileTranscriptionRequest?
        if case let .transcribeFile(r) = command {
            guard fileJob == nil else {
                output.send(.error(code: .fileFailed,
                                   message: "Transcription du fichier impossible : un autre fichier est en cours.",
                                   recoverable: true))
                return
            }
            fileJob = (r.requestId, CancelFlag())
            request = r
        }
        let job = JobProcess(executable: program.0, arguments: program.1)
        jobProcesses[ObjectIdentifier(job)] = job
        if request != nil { fileProcess = job }
        Task { await self.runJobProcess(job, line: line, request: request, failure: failure) }
    }

    private func runJobProcess(_ job: JobProcess, line: String, request: FileTranscriptionRequest?,
                               failure: (code: ErrorCode, message: String)) async {
        if let pendingStop {
            await pendingStop.value
        }
        if session == nil, activeDictation == nil {
            cancelDictationIdleUnload()
            await models.unload()
        }
        let output = self.output
        var answered = false
        do {
            answered = try await job.run(command: line, over: { self.leaveFile(job) }) { output.sendEncoded($0) }
        } catch {
            Log.error("job process could not start: \(error)")
        }
        jobProcesses[ObjectIdentifier(job)] = nil
        if let request {
            leaveFile(job)
            // Left behind by a job process that crashed.
            let wav = URL(fileURLWithPath: request.audioDir, isDirectory: true)
                .appendingPathComponent(FileTranscriptionRequest.decodedFile)
            try? FileManager.default.removeItem(at: wav)
        }
        if !answered, !shuttingDown {
            output.send(.error(code: failure.code, message: failure.message, recoverable: true))
        }
    }

    /// The file that `job` reads is over: another one may be asked for.
    private func leaveFile(_ job: JobProcess) {
        guard fileProcess === job else { return }
        (fileProcess, fileJob) = (nil, nil)
    }

    /// In the job process (`khairan-audio --job`): runs the job of `line` and returns once it
    /// answered. `cancel_file` reaches it through `handle(line:)` meanwhile.
    func runJob(line: String) async {
        switch CommandParser.parse(line) {
        case let .success(.diarize(meetingId, audioDir, file, voiceprints)):
            await diarize(meetingId: meetingId, audioDir: audioDir, file: file, voiceprints: voiceprints)
        case let .success(.retranscribe(meetingId, audioDir, language, vocabulary, items)):
            await retranscribe(meetingId: meetingId, audioDir: audioDir, language: language,
                               vocabulary: vocabulary, items: items)
        case let .success(.transcribeFile(request)):
            let cancel = CancelFlag()
            fileJob = (request.requestId, cancel)
            await transcribeFile(request, cancel: cancel)
        case .success:
            output.send(.error(code: .badCommand, message: "khairan-audio --job : commande de travail attendue",
                               recoverable: false))
        case let .failure(error):
            output.send(.error(code: .badCommand, message: error.message, recoverable: false))
        }
    }

    // MARK: Fichiers

    /// `transcribe_file`: decode, transcribe by excerpt, diarize; one `file_done` or one `file_*`
    /// error, never both. The decoded audio is deleted whatever the outcome.
    private func transcribeFile(_ request: FileTranscriptionRequest, cancel: CancelFlag) async {
        let started = Date()
        let id = request.requestId
        let output = self.output
        let throttle = ProgressThrottle { stage, done, total in
            output.send(.fileProgress(requestId: id, stage: stage, done: done, total: total))
        }
        let wav = URL(fileURLWithPath: request.audioDir, isDirectory: true).appendingPathComponent(FileTranscriptionRequest.decodedFile)
        defer {
            try? FileManager.default.removeItem(at: wav)
            fileJob = nil
        }
        do {
            let duration = try await MediaDecoder.decode(URL(fileURLWithPath: request.file), to: wav, cancel: cancel) { done, total in
                throttle.report(.decode, done: done, total: total)
            }
            throttle.report(.decode, done: duration, total: duration, force: true)
            Log.info("file decoded: \(String(format: "%.1f", duration)) s of audio in \(String(format: "%.1f", Date().timeIntervalSince(started))) s")
            try cancel.check()

            let recognize = try await fileRecognizer(language: request.language, live: request.live, cancel: cancel)
            let source: AudioClipSource
            do {
                source = try WavClipReader(wav)
            } catch {
                throw FileImportError.failed("audio décodé illisible (\(error))")
            }
            let vad = await models.makeVAD()
            throttle.report(.transcribe, done: 0, total: duration, force: true)
            let sentences = try await FileTranscriber.transcribe(
                source: source, vad: vad, language: request.language,
                corrector: VocabularyCorrector(vocabulary: request.vocabulary), cancel: cancel,
                recognize: recognize,
                progress: { throttle.report(.transcribe, done: $0, total: duration) },
                emit: { t0, t1, text in output.send(.fileSegment(requestId: id, t0: t0, t1: t1, text: text)) })
            throttle.report(.transcribe, done: duration, total: duration, force: true)
            Log.info("file transcribed: \(sentences) sentences (\(vad.name) voice detection)")

            var turns: [DiarizationTurn] = []
            var voiceprints: [Voiceprint] = []
            if request.diarize && sentences > 0 {
                try cancel.check()
                throttle.report(.diarize, done: 0, total: duration, force: true)
                (turns, voiceprints) = await fileTurns(wav, voiceprints: request.voiceprints)
                throttle.report(.diarize, done: duration, total: duration, force: true)
            }
            try cancel.check()
            output.send(.fileDone(requestId: id, duration: duration, turns: turns, voiceprints: voiceprints))
            Log.info("file transcription done in \(String(format: "%.1f", Date().timeIntervalSince(started))) s")
        } catch {
            let failure = MediaDecoder.classify(error)
            if failure == .cancelled {
                Log.info("file transcription stopped (cancelled)")
            } else {
                Log.warn("file transcription: \(failure)")
            }
            output.send(.error(code: failure.code, message: failure.description, recoverable: true))
        }
        await models.releaseDiarizer()
        if session == nil, activeDictation == nil {
            cancelDictationIdleUnload()
            await models.unload()
        }
    }

    /// The model that transcribes a file: the end-of-meeting one in `language`, else (a language it
    /// does not know), or when `live`, the live one with `language` as its hint, which may have to be
    /// downloaded first. When `live`, what this model writes on noise is left out, as while listening.
    private func fileRecognizer(language: String, live: Bool, cancel: CancelFlag) async throws -> ([Float]) async throws -> String {
        if !live {
            do {
                let final = try await models.finalRecognizer(language: language, captureRunning: session != nil)
                return { try await final.transcribe($0) }
            } catch {
                Log.warn("file transcription: end-of-meeting model unavailable for \(language) (\(error)): live model used")
            }
        }
        let models = self.models
        guard let recognizer = try await cancel.waitFor({ await models.recognizer() }) else {
            throw FileImportError.noModel
        }
        return { samples in
            let (text, confidence) = try await recognizer.transcribeDetailed(samples, language: language)
            let duration = Double(samples.count) / AudioFormat.sampleRate
            if live, !text.isEmpty, let why = HallucinationFilter.rejection(
                text: text, confidence: confidence, duration: duration, rmsDb: HallucinationFilter.rmsDb(samples)
            ) {
                Log.info("file: sentence dropped (\(text.count) chars, \(String(format: "%.1f", duration)) s): \(why)")
                return ""
            }
            return text
        }
    }

    /// Speaker turns of the decoded file; none when diarization fails (the transcript is kept).
    private func fileTurns(_ wav: URL, voiceprints: Bool) async -> (turns: [DiarizationTurn], voiceprints: [Voiceprint]) {
        do {
            let diarizer = try await models.diarizer(captureRunning: session != nil)
            return try await runDiarization(fileURL: wav, diarizer: diarizer, voiceprints: voiceprints)
        } catch SpeakerDiarizerError.noSpeech {
            return ([], [])
        } catch {
            Log.warn("file diarization failed (\(error)): speakers left unnamed")
            return ([], [])
        }
    }

    // MARK: Apps surveillées

    private func snapshotChanged(_ snapshot: CallSnapshot) {
        // La session ignore une source identique à la précédente.
        session?.updateTapSource(tapSource(for: snapshot))
    }

    /// Processus à taper : ceux des apps de `start.apps` (ou de toutes les apps surveillées).
    private func tapSource(for snapshot: CallSnapshot) -> TapSource {
        let apps = CaptureAppSelection.resolve(requested: captureRequest, watched: snapshot.apps.map(\.app)).apps
        return TapSource(appNames: apps.map(\.name), processes: snapshot.processObjects(forApps: apps.map(\.id)))
    }

    // MARK: Arrêt

    /// Arrêt propre : capture coupée (segments vidés si possible en 5 s), sortie vidée, exit(0).
    func shutdown(reason: String) async {
        guard !shuttingDown else { return }
        shuttingDown = true
        Log.info("arrêt (\(reason))")
        monitor.stop()
        // The release events hop to the main queue and may not go out before the process exits;
        // the core releases held hotkeys itself when the sidecar goes away (R6).
        hotkeyMonitor.update([])
        deviceWatcher.stop()
        feedback.stop()
        cancelDictationIdleUnload()
        pendingDictationId = nil
        // A paste stopped here still puts the clipboard back.
        if let insertion {
            insertion.cancel.cancel()
            await runWithTimeout(seconds: 2) { await insertion.task.value }
        }
        if let active = activeDictation {
            activeDictation = nil
            switch active.source {
            case let .capture(s): s.cancelDictation()
            case let .standalone(stream): stream.cancel()
            case let .transcribing(cancel): cancel.cancel()
            }
        }
        for job in jobProcesses.values {
            job.terminate()
        }
        if let s = session {
            session = nil
            await runWithTimeout(seconds: 5) { await s.stop() }
            output.send(.state(.stopped))
        }
        output.drain()
        exit(0)
    }
}
