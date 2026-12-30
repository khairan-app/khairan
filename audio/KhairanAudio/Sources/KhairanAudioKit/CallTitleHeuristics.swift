// Heuristiques pures (testées, sans accessibilité) : parmi les titres des fenêtres d'une app
// de visio, lequel désigne l'appel en cours ?
//
// - Teams : fenêtre de réunion séparée, titre nettoyé de « | Microsoft Teams » (inchangé) ;
// - Slack : fenêtre du huddle (« Huddle… », « Appel… ») avec le nom du canal ;
// - Zoom : fenêtre « Zoom Meeting » / « Réunion Zoom » (sujet si le titre en contient un) ;
// - navigateurs : onglet actif « Meet – … » (Google Meet) ;
// - autres apps : titre de la fenêtre au premier plan, sauf titre générique (nom de l'app, vide).
//
// `nil` plutôt qu'un titre faux : le contrat autorise `"title": null`.
// À VÉRIFIER (spike S1-bis) : titres réels des fenêtres de huddle Slack, de Zoom en français et
// des onglets Meet ; les exemples des tests sont plausibles mais non relevés sur un Mac.
// La lecture des fenêtres elles-mêmes est dans `CallWindowTitle` (CallMonitor.swift).

import Foundation

struct WindowCandidate: Equatable {
    var title: String
    /// Fenêtre principale de l'app (AXMain).
    var isMain: Bool
    /// Fenêtre au premier plan de l'app (AXFocusedWindow).
    var isFocused: Bool = false
}

/// Famille d'app, qui choisit l'heuristique de titre.
enum CallAppKind: Equatable {
    case teams, slack, zoom, browser, other
}

enum CallTitleHeuristics {
    /// Préfixes de bundle des navigateurs courants (minuscules).
    static let browserBundlePrefixes = [
        "com.google.chrome", "com.microsoft.edgemac", "company.thebrowser.browser", "com.brave.browser",
        "org.mozilla.firefox", "com.apple.safari", "com.operasoftware.opera", "com.vivaldi.vivaldi",
        "org.chromium.chromium",
    ]

    /// Identifiants d'app traités comme « Meet dans un navigateur ».
    static let browserAppIDs: Set<String> = ["meet", "google-meet", "googlemeet", "browser", "navigateur", "navigateurs"]

    static func kind(of app: WatchedApp) -> CallAppKind {
        let id = TitleText.fold(app.id)
        let prefixes = app.bundlePrefixes.map { $0.lowercased() }
        func hasPrefix(_ p: String) -> Bool { prefixes.contains { $0.hasPrefix(p) } }
        if id == "teams" || hasPrefix("com.microsoft.teams") { return .teams }
        if id == "slack" || hasPrefix("com.tinyspeck.slackmacgap") { return .slack }
        if id == "zoom" || hasPrefix("us.zoom.") { return .zoom }
        if browserAppIDs.contains(id)
            || prefixes.contains(where: { p in browserBundlePrefixes.contains { p.hasPrefix($0) } })
        {
            return .browser
        }
        return .other
    }

    /// Titre de l'appel pour `app` d'après les fenêtres de ses processus, ou `nil`.
    static func pickTitle(for app: WatchedApp, windows: [WindowCandidate]) -> String? {
        switch kind(of: app) {
        case .teams: return TeamsTitleHeuristics.pickMeetingTitle(windows)
        case .slack: return slackHuddleTitle(windows)
        case .zoom: return zoomMeetingTitle(windows)
        case .browser: return meetTabTitle(windows)
        case .other: return foregroundTitle(windows, appNames: [app.name, app.id])
        }
    }

    // MARK: Slack

    /// Mots (entiers) qui signalent la fenêtre d'un huddle ou d'un appel Slack.
    static let slackCallHints = ["huddle", "huddles", "appel", "call", "meeting", "reunion"]

    /// « Huddle : #equipe-flotte - Acme - Slack » → « Huddle : #equipe-flotte ».
    /// Sans fenêtre de huddle (huddle réduit dans la barre latérale) : `nil`, car le canal
    /// affiché dans la fenêtre principale n'est pas forcément celui de l'appel.
    static func slackHuddleTitle(_ windows: [WindowCandidate]) -> String? {
        var best: (title: String, score: Int)?
        for window in windows {
            let parts = TitleText.parts(TitleText.stripDecorations(window.title))
                .filter { TitleText.fold($0) != "slack" }
            guard let index = parts.firstIndex(where: { TitleText.containsWord($0, anyOf: slackCallHints) }) else {
                continue
            }
            var title = parts[index]
            // « Huddle - #canal - Acme - Slack » : le mot seul ne dit rien, on garde la partie suivante.
            if TitleText.words(title).count <= 1, index + 1 < parts.count {
                title += " - " + parts[index + 1]
            }
            var score = 2
            if title.contains("#") || title.contains("@") { score += 1 }
            // Le huddle agrandi s'ouvre dans une fenêtre à part, non principale.
            if !window.isMain { score += 1 }
            if score > (best?.score ?? 0) { best = (title, score) }
        }
        return best?.title
    }

    // MARK: Zoom

    /// Libellés de la fenêtre de réunion de Zoom (comparés sans casse ni accents).
    static let zoomMeetingMarkers = ["Zoom Meeting", "Réunion Zoom", "Zoom Réunion", "Zoom Webinar", "Webinaire Zoom"]

    /// « Zoom Meeting » → « Zoom Meeting » ; « Daily – Zoom Meeting » → « Daily ».
    /// La fenêtre d'accueil (« Zoom », « Zoom Workplace ») ne donne rien.
    static func zoomMeetingTitle(_ windows: [WindowCandidate]) -> String? {
        var best: (title: String, score: Int)?
        for window in windows {
            let raw = TitleText.stripDecorations(window.title)
            guard let range = zoomMeetingMarkers.lazy
                .compactMap({ raw.range(of: $0, options: [.caseInsensitive, .diacriticInsensitive]) })
                .first
            else { continue }
            let marker = String(raw[range])
            let remainder = raw.replacingCharacters(in: range, with: " | ")
            let topic = TitleText.parts(remainder).first { !isZoomGeneric($0) }
            let score = topic == nil ? 2 : 3
            if score > (best?.score ?? 0) { best = (topic ?? marker, score) }
        }
        return best?.title
    }

    private static func isZoomGeneric(_ part: String) -> Bool {
        let folded = TitleText.fold(part)
        if ["", "zoom", "zoom workplace", "zoom.us"].contains(folded) { return true }
        // « 40-Minutes » : limite de durée des comptes gratuits.
        if folded.range(of: #"^\d+\s*-?\s*min(ute)?s?$"#, options: .regularExpression) != nil { return true }
        return !folded.contains(where: \.isLetter)
    }

    // MARK: Navigateurs (Google Meet)

    /// Noms de navigateurs ajoutés en fin de titre de fenêtre (ce qui suit est le profil).
    static let browserNames: Set<String> = [
        "google chrome", "chrome", "chromium", "safari", "microsoft edge", "edge", "arc", "firefox",
        "mozilla firefox", "brave", "brave browser", "opera", "vivaldi",
    ]

    /// « Meet – Point hebdo - Google Chrome - Travail » → « Point hebdo » ;
    /// « Meet - abc-defg-hij - Google Chrome » → « Google Meet ».
    /// Seul l'onglet actif de chaque fenêtre est visible par l'accessibilité.
    static func meetTabTitle(_ windows: [WindowCandidate]) -> String? {
        var best: (title: String, score: Int)?
        for window in TitleText.foregroundFirst(windows) {
            var parts = TitleText.parts(TitleText.stripDecorations(window.title))
            if let cut = parts.firstIndex(where: { browserNames.contains(TitleText.fold($0)) }) {
                parts = Array(parts[..<cut])
            }
            var isMeet = false
            var rest: [String] = []
            for part in parts {
                let folded = TitleText.fold(part)
                if folded == "meet" || folded == "google meet" {
                    isMeet = true
                } else if folded.hasPrefix("meet:") || folded.hasPrefix("google meet:") {
                    // « Meet: Point hebdo »
                    isMeet = true
                    if let colon = part.firstIndex(of: ":") {
                        let topic = part[part.index(after: colon)...].trimmingCharacters(in: .whitespaces)
                        if !topic.isEmpty { rest.append(topic) }
                    }
                } else if !isMeetCode(folded) {
                    rest.append(part)
                }
            }
            guard isMeet else { continue }
            var score = rest.isEmpty ? 2 : 4
            if window.isFocused { score += 1 }
            if score > (best?.score ?? 0) { best = (rest.first ?? "Google Meet", score) }
        }
        return best?.title
    }

    /// Code de réunion Meet : `abc-defg-hij`.
    static func isMeetCode(_ folded: String) -> Bool {
        folded.range(of: #"^[a-z]{3}-[a-z]{4}-[a-z]{3}$"#, options: .regularExpression) != nil
    }

    // MARK: Par défaut

    /// Titre de la fenêtre au premier plan (à défaut la fenêtre principale), débarrassé du
    /// nom de l'app ; `nil` si ce qui reste est générique (nom de l'app seul, vide).
    static func foregroundTitle(_ windows: [WindowCandidate], appNames: [String]) -> String? {
        let generic = Set(appNames.map(TitleText.fold)).union(["", "untitled", "sans titre"])
        var ordered = windows.filter(\.isFocused) + windows.filter { $0.isMain && !$0.isFocused }
        // L'accessibilité n'a signalé ni fenêtre au premier plan ni fenêtre principale.
        if ordered.isEmpty { ordered = windows }
        for window in ordered {
            let parts = TitleText.parts(TitleText.stripDecorations(window.title))
                .filter { !generic.contains(TitleText.fold($0)) }
            if let first = parts.first { return first }
        }
        return nil
    }
}

// MARK: - Teams (heuristique d'origine)

/// Heuristique pure (testée) : quel titre de fenêtre Teams ressemble à une réunion ?
enum TeamsTitleHeuristics {
    /// What the main window shows, and its notifications: the title begins with it, and no meeting is named after it.
    static let tabs: Set<String> = [
        "chat", "conversation", "conversations", "activite", "activity", "calendrier", "calendar",
        // The tab of the channels, called as the app in English.
        "equipes", "equipes et canaux", "teams", "teams and channels", "teams et canaux",
        "appels", "calls", "fichiers", "files", "onedrive",
        "applications", "apps", "aide", "help", "parametres", "settings", "notifications",
        "communautes", "communities", "reseau", "network", "nouveau message", "new message",
        "notification", "microsoft teams notification", "partage d'ecran", "screen sharing",
        "meet", "reunions", "clavardage", "copilot",
        // A window of one pixel that nobody sees.
        "teams nrc",
    ]

    /// What stands for the name of a meeting that was given none.
    static let unnamed: Set<String> = [
        "meeting", "reunion", "(no title)", "(sans titre)", "meet now", "reunion instantanee", "new meeting", "nouvelle reunion",
        "microsoft teams meeting", "reunion microsoft teams",
    ]

    /// What Teams writes before the name of a meeting on the windows that go with its own: where one joins it, the small one
    /// that stays in view, and what is taken out of it. From Teams' own language files (December 2026), in English and in French.
    static let aroundAMeeting: Set<String> = [
        "meeting join", "rejoindre la reunion",
        "meeting compact view", "affichage compact de reunion", "affichage compact de la reunion",
        "shared content", "contenu partage", "captions", "sous-titres", "interpreters", "interpretes", "rtt",
    ]

    /// Mots qui signalent une réunion.
    static let meetingHints = [
        "reunion", "meeting", "daily", "standup", "stand-up", "sync", "point", "rétro", "retro",
        "sprint", "planning", "demo", "weekly", "hebdo", "revue", "review", "comite", "copil",
        "atelier", "workshop", "kick-off", "kickoff", "1:1", "entretien", "appel avec", "call with",
        "refinement", "grooming", "brief",
    ]

    static func pickMeetingTitle(_ windows: [WindowCandidate]) -> String? {
        var best: (title: String, score: Int)?
        for window in windows {
            guard let (name, surely) = meeting(window.title) else { continue }
            let folded = fold(name)
            var score = surely ? 5 : meetingHints.contains(where: { folded.contains(fold($0)) }) ? 4 : 1
            // Le nouveau Teams ouvre la réunion dans une fenêtre séparée, non principale.
            if !window.isMain { score += 1 }
            if score > (best?.score ?? 0) { best = (name, score) }
        }
        return best?.title
    }

    /// The meeting that a window of Teams may be about, and whether it surely is a meeting's. Its name comes first, then the
    /// organisation and the account of a user who has several, then the app: « Weekly sync | Acme | robin@acme.example |
    /// Microsoft Teams ». The main window begins with the tab it shows instead (« Chat | Robin Lake | … »): what follows a tab
    /// names no meeting.
    static func meeting(_ raw: String) -> (name: String, surely: Bool)? {
        var parts = TitleText.stripDecorations(raw).components(separatedBy: "|")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        guard let first = parts.first else { return nil }
        // The app may come after a dash instead. Beside a bar, a dash is the name's own.
        if parts.count == 1 { parts[0] = stripDashSuffix(first) }
        let surely = aroundAMeeting.contains(fold(parts[0]))
        let start = surely ? 1 : 0
        // A name may hold bars too, and between them the app's name or an address: its end is looked for from the end of the
        // title. Without what Teams adds, nothing tells where it is.
        let app = parts.lastIndex { namesTeams(fold($0)) }
        var account = parts.lastIndex(where: isAddress)
        if let app { account = app > 0 && isAddress(parts[app - 1]) ? app - 1 : nil }
        var end = account.flatMap { $0 > 0 ? $0 - 1 : nil } ?? app ?? min(start + 1, parts.count)
        // The app may be named twice, in full: « Teams » alone is the meeting's own.
        while end > start, namesTeamsInFull(fold(parts[end - 1])) { end -= 1 }
        guard start < end, surely || !tabs.contains(fold(parts[start])) else { return nil }
        let name = parts[start..<end].joined(separator: " | ")
        return unnamed.contains(fold(name)) ? nil : (name, surely)
    }

    /// « robin@acme.example », and not a name that has an « @ » in it.
    private static func isAddress(_ part: String) -> Bool {
        guard let at = part.firstIndex(of: "@"), at > part.startIndex, !part.contains(" ") else { return false }
        return part[at...].contains(".")
    }

    private static func namesTeams(_ part: String) -> Bool {
        part == "teams" || namesTeamsInFull(part)
    }

    private static func namesTeamsInFull(_ part: String) -> Bool {
        part == "microsoft teams" || part.hasPrefix("microsoft teams (")
    }

    /// « Daily – Microsoft Teams » → « Daily ».
    private static func stripDashSuffix(_ s: String) -> String {
        for sep in [" - ", " – ", " — "] {
            if let range = s.range(of: sep, options: .backwards) {
                let tail = s[range.upperBound...]
                if namesTeams(fold(String(tail))) {
                    return String(s[..<range.lowerBound]).trimmingCharacters(in: .whitespaces)
                }
            }
        }
        return s
    }

    static func fold(_ s: String) -> String {
        TitleText.fold(s)
    }
}

// MARK: - Outils de texte

enum TitleText {
    /// Minuscules, sans accents, sans espaces aux extrémités.
    static func fold(_ s: String) -> String {
        s.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: Locale(identifier: "fr_FR"))
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Mots (lettres et chiffres) du texte replié.
    static func words(_ s: String) -> [String] {
        fold(s).split(whereSeparator: { !$0.isLetter && !$0.isNumber }).map(String.init)
    }

    /// Vrai si l'un des `hints` (repliés) est un mot entier de `s`.
    static func containsWord(_ s: String, anyOf hints: [String]) -> Bool {
        let w = Set(words(s))
        return hints.contains { w.contains(fold($0)) }
    }

    /// Découpe un titre de fenêtre sur ses séparateurs usuels (« | », « - », « – », « — », « · »
    /// entourés d'espaces : « stand-up » ou « abc-defg-hij » restent entiers).
    static func parts(_ s: String) -> [String] {
        let sentinel = "\u{1F}"
        var t = s
        for sep in [" | ", "|", " - ", " – ", " — ", " · "] {
            t = t.replacingOccurrences(of: sep, with: sentinel)
        }
        return t.components(separatedBy: sentinel)
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
    }

    /// Retire les décorations de début de titre : compteur de non-lus « (3) », puces « • ● * ».
    static func stripDecorations(_ s: String) -> String {
        s.replacingOccurrences(of: #"^\s*(\(\d+\)|[•●*])\s*"#, with: "", options: .regularExpression)
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Fenêtre au premier plan d'abord, puis principale, puis les autres (ordre stable).
    static func foregroundFirst(_ windows: [WindowCandidate]) -> [WindowCandidate] {
        windows.filter(\.isFocused)
            + windows.filter { $0.isMain && !$0.isFocused }
            + windows.filter { !$0.isMain && !$0.isFocused }
    }
}
