// Apple's engine does not run in a simulator (`SpeechTranscriber.isAvailable` is false there). The words of the made-up
// sound are read in `made-up/script.json` instead, as the engine would give them. Compiled for simulators only.

#if targetEnvironment(simulator)
  import Foundation

  extension PhoneText {
    static func listen(_ work: ListenArgs, heard: @escaping ([Heard], Double) -> Void) async throws -> any Listens {
      try MadeUpListening(work, heard: heard)
    }
  }

  final class MadeUpListening: Listens, @unchecked Sendable {
    private struct Script: Decodable {
      struct Sentence: Decodable {
        let t0: Double
        let t1: Double
        let text: String
      }
      let seconds: Double
      let sentences: [Sentence]
    }

    private static let file = URL.applicationSupportDirectory.appending(path: "\(Bundle.main.bundleIdentifier ?? "")/made-up/script.json")
    static var isThere: Bool { FileManager.default.fileExists(atPath: file.path) }

    private let script: Script
    private let heard: ([Heard], Double) -> Void
    /// Listened to up to there, and given up to there.
    private var at: Double
    private var given: Double

    init(_ work: ListenArgs, heard: @escaping ([Heard], Double) -> Void) throws {
      script = try JSONDecoder().decode(Script.self, from: Data(contentsOf: Self.file))
      self.heard = heard
      at = work.from
      given = work.from
    }

    func goOn(to: Double, silence: Double?) async throws {
      at = max(at, to)
      if let silence { give(min(silence, at)) }
    }

    func finish() async throws { give(at) }
    func close() async {}

    /// The script is played over and over. A sentence lasts as long for each of its letters.
    private func give(_ until: Double) {
      var words: [Heard] = []
      for turn in Int(given / script.seconds)...Int(until / script.seconds) {
        for sentence in script.sentences {
          let start = Double(turn) * script.seconds
          let pieces = sentence.text.split(separator: " ")
          let letter = (sentence.t1 - sentence.t0) / Double(max(1, pieces.reduce(0) { $0 + $1.count }))
          var t = start + sentence.t0
          for piece in pieces {
            let end = t + letter * Double(piece.count)
            if t >= given, t < until { words.append(Heard(t0: t, t1: min(end, until), text: " \(piece)")) }
            t = end
          }
        }
      }
      given = max(given, until)
      heard(words, until)
    }
  }
#endif
