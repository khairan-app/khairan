// What writes the text of a recording: Apple's own engine, on the phone. It reads the file as far as it is told to; what
// it hears is cut into sentences on the Rust side.

import AVFoundation
import Speech

struct ListenArgs: Decodable {
  let which: Int
  let path: String
  let from: Double
  let language: String
  let vocabulary: [String]
}

struct GoOnArgs: Decodable {
  let which: Int
  let to: Double
  /// Nobody speaks at that second, a little before `to`: all that was said before is given.
  let silence: Double?
}

/// Words, in seconds of the recording.
struct Heard: Encodable {
  let t0: Double
  let t1: Double
  let text: String
}

/// A language the engine can write; `ready`: the phone has it already.
struct WrittenLanguage: Encodable {
  let code: String
  let ready: Bool
}

struct TextFailure: LocalizedError {
  let errorDescription: String?

  static func unsupported(_ language: String) -> TextFailure { TextFailure(errorDescription: "no text in \(language) on this phone") }
}

#if !targetEnvironment(simulator)
  extension PhoneText {
    static func listen(_ work: ListenArgs, heard: @escaping ([Heard], Double) -> Void) async throws -> any Listens {
      try await Listening(work, heard: heard)
    }
  }
#endif

enum PhoneText {
  /// `ready`, `missing` (the language is still to be fetched), or `unsupported`.
  /// `kept`: the languages this app still needs.
  static func state(_ language: String, kept: [String]) async -> String {
    #if targetEnvironment(simulator)
      if MadeUpListening.isThere { return "ready" }
    #endif
    guard let writer = await writer(language) else { return "unsupported" }
    switch await AssetInventory.status(forModules: [writer]) {
    case .installed: return "ready"
    case .supported, .downloading:
      // A language iOS has shows as missing as long as this app has not said that it needs it.
      guard let locale = writer.selectedLocales.first, await SpeechTranscriber.installedLocales.contains(where: { same($0, locale) }) else { return "missing" }
      await makeRoom(for: locale, kept: kept + [language])
      _ = try? await AssetInventory.reserve(locale: locale)
      return await AssetInventory.status(forModules: [writer]) == .installed ? "ready" : "missing"
    default: return "unsupported"
    }
  }

  /// The languages a meeting may be written in. Listing them asks iOS for none of them.
  static func languages() async -> [WrittenLanguage] {
    #if targetEnvironment(simulator)
      if MadeUpListening.isThere { return ["fr", "en", "es"].map { WrittenLanguage(code: $0, ready: $0 != "es") } }
    #endif
    guard SpeechTranscriber.isAvailable else { return [] }
    let installed = await SpeechTranscriber.installedLocales
    var codes = Set<String>()
    for locale in await SpeechTranscriber.supportedLocales {
      if let code = locale.language.languageCode?.identifier { codes.insert(code) }
    }
    var languages: [WrittenLanguage] = []
    for code in codes.sorted() {
      guard let locale = await writer(code)?.selectedLocales.first else { continue }
      languages.append(WrittenLanguage(code: code, ready: installed.contains { same($0, locale) }))
    }
    return languages
  }

  private static func same(_ a: Locale, _ b: Locale) -> Bool { a.identifier(.bcp47) == b.identifier(.bcp47) }

  private static func makeRoom(for locale: Locale, kept: [String]) async {
    let reserved = await AssetInventory.reservedLocales
    guard !reserved.contains(where: { same($0, locale) }) else { return }
    guard let out = Languages.toRelease(reserved, most: AssetInventory.maximumReservedLocales, kept: kept) else { return }
    await AssetInventory.release(reservedLocale: out)
  }

  /// Asks iOS for the language. It fetches it itself, for all the apps of the phone.
  static func fetch(_ language: String, kept: [String], progress: @escaping (Double) -> Void) async throws {
    guard let writer = await writer(language) else { throw TextFailure.unsupported(language) }
    if let locale = writer.selectedLocales.first { await makeRoom(for: locale, kept: kept + [language]) }
    guard let request = try await AssetInventory.assetInstallationRequest(supporting: [writer]) else { return }
    let watching = Task {
      while !Task.isCancelled {
        progress(request.progress.fractionCompleted)
        try await Task.sleep(for: .milliseconds(500))
      }
    }
    defer { watching.cancel() }
    try await request.downloadAndInstall()
  }

  static func writer(_ language: String) async -> SpeechTranscriber? {
    guard SpeechTranscriber.isAvailable, let locale = await SpeechTranscriber.supportedLocale(equivalentTo: Locale(identifier: language))
    else { return nil }
    return SpeechTranscriber(locale: locale, transcriptionOptions: [], reportingOptions: [], attributeOptions: [.audioTimeRange])
  }
}

/// One recording being listened to.
protocol Listens: AnyObject, Sendable {
  func goOn(to: Double, silence: Double?) async throws
  func finish() async throws
  func close() async
}

/// By Apple's engine.
final class Listening: Listens, @unchecked Sendable {
  /// Seconds given to the engine at once.
  private static let step = 1.0

  private let analyzer: SpeechAnalyzer
  private let recording: Recording
  private let results: Task<Void, any Error>

  /// `heard`: what was understood, in order, and the second before which nothing will be added.
  init(_ work: ListenArgs, heard: @escaping ([Heard], Double) -> Void) async throws {
    guard let writer = await PhoneText.writer(work.language) else { throw TextFailure.unsupported(work.language) }
    guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [writer], considering: Recording.format),
      format.sampleRate == Recording.rate, format.channelCount == 1
    else { throw TextFailure(errorDescription: "the engine does not take the sound of a recording") }
    analyzer = SpeechAnalyzer(modules: [writer], options: .init(priority: .utility, modelRetention: .whileInUse))
    recording = try Recording(work.path, from: work.from, format: format)
    let context = AnalysisContext()
    context.contextualStrings[.general] = work.vocabulary
    try await analyzer.setContext(context)
    try await analyzer.prepareToAnalyze(in: format)
    results = Task {
      for try await result in writer.results where result.isFinal {
        heard(Self.words(result), result.resultsFinalizationTime.seconds)
      }
    }
  }

  /// `silence` is a little before `to`. Asked at the very end of what it was given, the engine never answers; asked after it
  /// was given what follows, it cuts the word that starts there.
  func goOn(to: Double, silence: Double?) async throws {
    while let input = try recording.next(Self.step, until: to) {
      _ = try await analyzer.analyzeSequence(AsyncStream { $0.yield(input); $0.finish() })
    }
    if let silence { try await analyzer.finalize(through: CMTime(seconds: silence, preferredTimescale: CMTimeScale(Recording.rate))) }
  }

  func finish() async throws {
    try await analyzer.finalizeAndFinishThroughEndOfInput()
    try await results.value
  }

  func close() async {
    results.cancel()
    await analyzer.cancelAndFinishNow()
  }

  private static func words(_ result: SpeechTranscriber.Result) -> [Heard] {
    result.text.runs.map { run in
      let time = run.audioTimeRange ?? result.range
      return Heard(t0: time.start.seconds, t1: time.end.seconds, text: String(result.text[run.range].characters))
    }
  }
}

/// The sound of a recording that may still grow, for the engine.
final class Recording {
  static let rate = 16_000.0
  static let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: rate, channels: 1, interleaved: true)
  private static let header = 44

  private let handle: FileHandle
  private let format: AVAudioFormat
  private var at: Int

  init(_ path: String, from: Double, format: AVAudioFormat) throws {
    handle = try FileHandle(forReadingFrom: URL(fileURLWithPath: path))
    self.format = format
    at = Int(max(0, from) * Self.rate)
  }

  /// At most `seconds` of what is there before `until`; none: nothing more.
  func next(_ seconds: Double, until: Double) throws -> AnalyzerInput? {
    let count = min(Int(seconds * Self.rate), Int((until * Self.rate).rounded()) - at)
    guard count > 0 else { return nil }
    try handle.seek(toOffset: UInt64(Self.header + at * 2))
    guard let bytes = try handle.read(upToCount: count * 2), bytes.count >= 2 else { return nil }
    let there = bytes.count / 2
    guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(there)) else {
      throw TextFailure(errorDescription: "no memory for the sound")
    }
    buffer.frameLength = AVAudioFrameCount(there)
    bytes.withUnsafeBytes { raw in
      for i in 0..<there {
        let sample = Int16(littleEndian: raw.loadUnaligned(fromByteOffset: i * 2, as: Int16.self))
        if let whole = buffer.int16ChannelData {
          whole[0][i] = sample
        } else {
          buffer.floatChannelData?[0][i] = Float(sample) / 32768
        }
      }
    }
    let start = CMTime(value: CMTimeValue(at), timescale: CMTimeScale(Self.rate))
    at += there
    return AnalyzerInput(buffer: buffer, bufferStartTime: start)
  }
}
