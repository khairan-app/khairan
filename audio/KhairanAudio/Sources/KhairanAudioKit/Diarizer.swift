// Diarisation hors ligne du canal « them » (après la réunion).
//
// Le moteur (FluidAudio, pipeline hors ligne) est derrière le protocole `SpeakerDiarizer`
// (FluidAudioBackend.swift). Ici : la mise en forme des tours de parole pour le message
// `{"type":"diarization","meeting_id":…,"turns":[{"t0":…,"t1":…,"speaker":"S1"}]}`.
//
// Les temps sont relatifs au début de them.wav, qui commence au `start` de la capture
// (les trous du tap sont comblés par du silence, voir ChannelPipeline) : ils sont donc
// directement comparables aux t0/t1 des segments.

import Foundation

struct RawSpeakerTurn: Equatable {
    var speakerId: String
    var start: Double
    var end: Double
}

enum DiarizationMapper {
    /// Model of `speakerDatabase` in FluidAudio's offline pipeline (WeSpeaker ResNet34, from
    /// pyannote community-1). Change it when a FluidAudio update brings another embedding model,
    /// and only then: vectors of two versions of the library with the same model stay comparable.
    static let voiceprintModel = "wespeaker-resnet34-community-1"
    /// Most voiceprints for one recording (the core keeps no more).
    static let maxVoiceprints = 100

    /// Renomme les locuteurs S1, S2… par ordre de première prise de parole, fusionne les
    /// tours consécutifs d'un même locuteur séparés de moins de `mergeGap` secondes.
    static func turns(from raw: [RawSpeakerTurn], mergeGap: Double = 0.3) -> [DiarizationTurn] {
        let (sorted, labels) = named(raw)
        var result: [DiarizationTurn] = []
        for turn in sorted {
            guard let label = labels[turn.speakerId] else { continue }
            if var last = result.last, last.speaker == label, turn.start - last.t1 <= mergeGap {
                last.t1 = max(last.t1, turn.end)
                result[result.count - 1] = last
            } else {
                result.append(DiarizationTurn(t0: turn.start, t1: turn.end, speaker: label))
            }
        }
        return result.map {
            DiarizationTurn(t0: JSONNumber.round($0.t0, decimals: 2),
                            t1: JSONNumber.round($0.t1, decimals: 2),
                            speaker: $0.speaker)
        }
    }

    /// The engine's vectors (`voices`, by `speakerId`) under the labels of `turns(from:)`, scaled
    /// to unit length, in label order. A speaker whose vector is missing, zero or not finite has
    /// none.
    static func voiceprints(from raw: [RawSpeakerTurn], voices: [String: [Float]]) -> [Voiceprint] {
        let (sorted, labels) = named(raw)
        var seconds: [String: Double] = [:]
        var order: [String] = []
        for turn in sorted {
            if seconds[turn.speakerId] == nil { order.append(turn.speakerId) }
            seconds[turn.speakerId, default: 0] += turn.end - turn.start
        }
        return order.prefix(maxVoiceprints).compactMap { id in
            guard let label = labels[id], let speech = seconds[id], let vector = unit(voices[id] ?? []) else { return nil }
            return Voiceprint(speaker: label, model: voiceprintModel, seconds: speech, vector: vector)
        }
    }

    /// The usable turns in time order, and the label of each of their speakers.
    private static func named(_ raw: [RawSpeakerTurn]) -> ([RawSpeakerTurn], [String: String]) {
        let sorted = raw
            .filter { $0.end > $0.start && $0.start.isFinite && $0.end.isFinite }
            .sorted { $0.start < $1.start }
        var labels: [String: String] = [:]
        for turn in sorted where labels[turn.speakerId] == nil {
            labels[turn.speakerId] = "S\(labels.count + 1)"
        }
        return (sorted, labels)
    }

    private static func unit(_ vector: [Float]) -> [Float]? {
        let norm = vector.reduce(0.0) { $0 + Double($1) * Double($1) }.squareRoot()
        guard norm.isFinite, norm > 0 else { return nil }
        return vector.map { Float(Double($0) / norm) }
    }
}

enum DiarizationError: Error, CustomStringConvertible {
    case missingFile(String)

    var description: String {
        switch self {
        case let .missingFile(path): return "Fichier audio introuvable : \(path)"
        }
    }
}

/// Chemin de `<audio_dir>/them.wav`, ou erreur si le fichier n'existe pas.
func diarizationInput(audioDir: String, file: String = "them.wav") throws -> URL {
    let url = URL(fileURLWithPath: audioDir, isDirectory: true).appendingPathComponent(file)
    guard FileManager.default.fileExists(atPath: url.path) else {
        throw DiarizationError.missingFile(url.path)
    }
    return url
}

/// Exécute la diarisation d'un fichier et met en forme les tours de parole. With `voiceprints`,
/// also one vector per speaker; without, the engine is not asked for them.
func runDiarization(fileURL: URL, diarizer: SpeakerDiarizer,
                    voiceprints: Bool = false) async throws -> (turns: [DiarizationTurn], voiceprints: [Voiceprint]) {
    let started = Date()
    let raw: [RawSpeakerTurn]
    var voices: [String: [Float]] = [:]
    if voiceprints {
        (raw, voices) = try await diarizer.diarizeWithVoices(fileURL: fileURL)
    } else {
        raw = try await diarizer.diarize(fileURL: fileURL)
    }
    let turns = DiarizationMapper.turns(from: raw)
    let found = DiarizationMapper.voiceprints(from: raw, voices: voices)
    let speakers = Set(turns.map(\.speaker)).count
    Log.info("diarisation : \(turns.count) tours, \(speakers) locuteurs, \(String(format: "%.1f", Date().timeIntervalSince(started))) s")
    // Only their number: a voiceprint is personal data.
    if voiceprints { Log.info("voiceprints: \(found.count)") }
    return (turns, found)
}
