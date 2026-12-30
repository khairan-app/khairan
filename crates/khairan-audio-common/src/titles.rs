//! Heuristiques pures (testées) : parmi les titres des fenêtres d'une app de visio, lequel
//! désigne l'appel en cours ? Port de `CallTitleHeuristics.swift`.
//!
//! - Teams : fenêtre de réunion, titre nettoyé de « | Microsoft Teams » ;
//! - Slack : fenêtre du huddle (« Huddle… », « Appel… ») avec le nom du canal ;
//! - Zoom : fenêtre « Zoom Meeting » / « Réunion Zoom » (sujet si le titre en contient un) ;
//! - navigateurs : onglet actif « Meet – … » (Google Meet) ;
//! - autres apps : titre de la fenêtre au premier plan, sauf titre générique.
//!
//! `None` plutôt qu'un titre faux : le contrat autorise `"title": null`.

use crate::protocol::WatchedApp;
use crate::text::fold;

#[derive(Debug, Clone, PartialEq)]
pub struct WindowCandidate {
    pub title: String,
    /// Fenêtre principale de l'app (sous X11 : la première fenêtre de premier niveau du processus).
    pub is_main: bool,
    /// Fenêtre active (`_NET_ACTIVE_WINDOW`).
    pub is_focused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Teams,
    Slack,
    Zoom,
    Browser,
    Other,
}

const BROWSER_PREFIXES: &[&str] = &[
    "chrome",
    "google-chrome",
    "chromium",
    "com.google.chrome",
    "org.chromium",
    "firefox",
    "org.mozilla.firefox",
    "msedge",
    "microsoft-edge",
    "com.microsoft.edge",
    "brave",
    "com.brave.browser",
    "vivaldi",
    "opera",
    "librewolf",
    "zen",
];
const BROWSER_APP_IDS: &[&str] = &["meet", "google-meet", "googlemeet", "browser", "navigateur", "navigateurs"];

pub fn kind(app: &WatchedApp) -> Kind {
    let id = fold(&app.id);
    let prefixes: Vec<String> = app.prefixes.iter().map(|p| p.to_lowercase()).collect();
    let has = |p: &str| prefixes.iter().any(|x| x.starts_with(p));
    if id == "teams" || has("teams") || has("com.github.ismaelmartinez.teams") || has("com.microsoft.teams") {
        return Kind::Teams;
    }
    if id == "slack" || has("slack") || has("com.slack") || has("com.tinyspeck") {
        return Kind::Slack;
    }
    if id == "zoom" || has("zoom") || has("us.zoom") {
        return Kind::Zoom;
    }
    if BROWSER_APP_IDS.contains(&id.as_str()) || prefixes.iter().any(|p| BROWSER_PREFIXES.iter().any(|b| p.starts_with(b))) {
        return Kind::Browser;
    }
    Kind::Other
}

pub fn pick_title(app: &WatchedApp, windows: &[WindowCandidate]) -> Option<String> {
    match kind(app) {
        Kind::Teams => teams_title(windows),
        Kind::Slack => slack_huddle_title(windows),
        Kind::Zoom => zoom_meeting_title(windows),
        Kind::Browser => meet_tab_title(windows),
        Kind::Other => foreground_title(windows, &[app.name.as_str(), app.id.as_str()]),
    }
}

// MARK: Outils

fn words(s: &str) -> Vec<String> {
    fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

fn contains_word(s: &str, hints: &[&str]) -> bool {
    let w = words(s);
    hints.iter().any(|h| w.contains(&fold(h)))
}

/// Découpe un titre sur ses séparateurs usuels (entourés d'espaces : « stand-up » reste entier).
pub fn parts(s: &str) -> Vec<String> {
    let mut t = s.to_string();
    for sep in [" | ", "|", " - ", " – ", " — ", " · "] {
        t = t.replace(sep, "\u{1F}");
    }
    t.split('\u{1F}').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect()
}

/// Retire les décorations de début de titre : compteur de non-lus « (3) », puces « • ● * ».
pub fn strip_decorations(s: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    #[expect(clippy::expect_used, reason = "the pattern is a valid regex literal, exercised by this module's unit tests")]
    let re = RE.get_or_init(|| regex::Regex::new(r"^\s*(\(\d+\)|[•●*])\s*").expect("valid regex literal"));
    re.replace(s, "").trim().to_string()
}

fn foreground_first(windows: &[WindowCandidate]) -> Vec<&WindowCandidate> {
    let mut v: Vec<&WindowCandidate> = windows.iter().filter(|w| w.is_focused).collect();
    v.extend(windows.iter().filter(|w| w.is_main && !w.is_focused));
    v.extend(windows.iter().filter(|w| !w.is_main && !w.is_focused));
    v
}

// MARK: Teams

/// What the main window shows, and its notifications: the title begins with it, and no meeting is named after it.
const TEAMS_TABS: &[&str] = &[
    "chat",
    "conversation",
    "conversations",
    "activite",
    "activity",
    "calendrier",
    "calendar",
    "equipes",
    "equipes et canaux",
    // The tab of the channels, called as the app in English.
    "teams",
    "teams and channels",
    "teams et canaux",
    "appels",
    "calls",
    "fichiers",
    "files",
    "onedrive",
    "applications",
    "apps",
    "aide",
    "help",
    "parametres",
    "settings",
    "notifications",
    "communautes",
    "communities",
    "reseau",
    "network",
    "nouveau message",
    "new message",
    "notification",
    "microsoft teams notification",
    "partage d'ecran",
    "screen sharing",
    "meet",
    "reunions",
    "clavardage",
    "copilot",
    // A window of one pixel that nobody sees.
    "teams nrc",
];
/// What stands for the name of a meeting that was given none.
const TEAMS_UNNAMED: &[&str] = &[
    "meeting",
    "reunion",
    "(no title)",
    "(sans titre)",
    "meet now",
    "reunion instantanee",
    "new meeting",
    "nouvelle reunion",
    "microsoft teams meeting",
    "reunion microsoft teams",
];
/// What Teams writes before the name of a meeting on the windows that go with its own: where one joins it, the small one that
/// stays in view, and what is taken out of it. From Teams' own language files (December 2026), in English and in French.
const TEAMS_AROUND: &[&str] = &[
    "meeting join",
    "rejoindre la reunion",
    "meeting compact view",
    "affichage compact de reunion",
    "affichage compact de la reunion",
    "shared content",
    "contenu partage",
    "captions",
    "sous-titres",
    "interpreters",
    "interpretes",
    "rtt",
];
const TEAMS_HINTS: &[&str] = &[
    "reunion",
    "meeting",
    "daily",
    "standup",
    "stand-up",
    "sync",
    "point",
    "rétro",
    "retro",
    "sprint",
    "planning",
    "demo",
    "weekly",
    "hebdo",
    "revue",
    "review",
    "comite",
    "copil",
    "atelier",
    "workshop",
    "kick-off",
    "kickoff",
    "1:1",
    "entretien",
    "appel avec",
    "call with",
    "refinement",
    "grooming",
    "brief",
];

pub fn teams_title(windows: &[WindowCandidate]) -> Option<String> {
    let mut best: Option<(String, i32)> = None;
    for w in windows {
        let Some((name, surely)) = teams_meeting(&w.title) else { continue };
        let folded = fold(&name);
        let mut score = if surely {
            5
        } else if TEAMS_HINTS.iter().any(|h| folded.contains(&fold(h))) {
            4
        } else {
            1
        };
        if !w.is_main {
            score += 1;
        }
        if score > best.as_ref().map(|b| b.1).unwrap_or(0) {
            best = Some((name, score));
        }
    }
    best.map(|b| b.0)
}

/// The meeting that a window of Teams may be about, and whether it surely is a meeting's. Its name comes first, then the
/// organisation and the account of a user who has several, then the app: « Weekly sync | Acme | robin@acme.example | Microsoft
/// Teams ». The main window begins with the tab it shows instead (« Chat | Robin Lake | … »): what follows a tab names no meeting.
fn teams_meeting(raw: &str) -> Option<(String, bool)> {
    let title = strip_decorations(raw);
    let mut parts: Vec<&str> = title.split('|').map(str::trim).filter(|p| !p.is_empty()).collect();
    // The app may come after a dash instead. Beside a bar, a dash is the name's own.
    if let [all] = parts.as_mut_slice() {
        *all = strip_teams_dash_suffix(all);
    }
    let known = |list: &[&str], part: &str| list.contains(&fold(part).as_str());
    let names_app = |part: &&str| names_teams(&fold(part));
    let surely = known(TEAMS_AROUND, parts.first()?);
    let start = usize::from(surely);
    // A name may hold bars too, and between them the app's name or an address: its end is looked for from the end of the title.
    // Without what Teams adds, nothing tells where it is.
    let app = parts.iter().rposition(names_app);
    let account = match app {
        Some(app) => app.checked_sub(1).filter(|before| is_address(parts[*before])),
        None => parts.iter().rposition(|p| is_address(p)),
    };
    let mut end = account.filter(|account| *account > 0).map(|account| account - 1).or(app).unwrap_or(start + 1);
    // The app may be named twice, in full: « Teams » alone is the meeting's own.
    while end > start && parts.get(end - 1).is_some_and(|part| names_teams_in_full(&fold(part))) {
        end -= 1;
    }
    let name = parts.get(start..end).filter(|name| !name.is_empty())?;
    if !surely && known(TEAMS_TABS, name[0]) {
        return None;
    }
    let name = name.join(" | ");
    (!known(TEAMS_UNNAMED, &name)).then_some((name, surely))
}

/// « robin@acme.example », and not a name that has an « @ » in it.
fn is_address(part: &str) -> bool {
    !part.contains(' ') && part.split_once('@').is_some_and(|(who, domain)| !who.is_empty() && domain.contains('.'))
}

fn names_teams(part: &str) -> bool {
    part == "teams" || names_teams_in_full(part)
}

fn names_teams_in_full(part: &str) -> bool {
    ["microsoft teams", "teams for linux"].contains(&part) || part.starts_with("microsoft teams (")
}

/// « Weekly sync – Microsoft Teams » → « Weekly sync ».
fn strip_teams_dash_suffix(s: &str) -> &str {
    let mut cuts = [" - ", " – ", " — "].into_iter().filter_map(|dash| s.rsplit_once(dash));
    cuts.find(|(_, end)| names_teams(&fold(end))).map_or(s, |(name, _)| name.trim())
}

// MARK: Slack

const SLACK_HINTS: &[&str] = &["huddle", "huddles", "appel", "call", "meeting", "reunion"];

pub fn slack_huddle_title(windows: &[WindowCandidate]) -> Option<String> {
    let mut best: Option<(String, i32)> = None;
    for w in windows {
        let ps: Vec<String> = parts(&strip_decorations(&w.title)).into_iter().filter(|p| fold(p) != "slack").collect();
        let Some(index) = ps.iter().position(|p| contains_word(p, SLACK_HINTS)) else { continue };
        let mut title = ps[index].clone();
        if words(&title).len() <= 1 && index + 1 < ps.len() {
            title = format!("{title} - {}", ps[index + 1]);
        }
        let mut score = 2;
        if title.contains('#') || title.contains('@') {
            score += 1;
        }
        if !w.is_main {
            score += 1;
        }
        if score > best.as_ref().map(|b| b.1).unwrap_or(0) {
            best = Some((title, score));
        }
    }
    best.map(|b| b.0)
}

// MARK: Zoom

const ZOOM_MARKERS: &[&str] = &["Zoom Meeting", "Réunion Zoom", "Zoom Réunion", "Zoom Webinar", "Webinaire Zoom"];

/// Only original character boundaries may be used to cut a folded title.
fn fold_with_boundaries(raw: &str) -> (String, Vec<Option<usize>>) {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    let mut folded = String::new();
    let mut boundaries = vec![Some(0)];
    for (offset, ch) in raw.char_indices() {
        let piece: String = ch.to_string().nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect();
        folded.push_str(&piece);
        boundaries.resize(folded.len() + 1, None);
        boundaries[folded.len()] = Some(offset + ch.len_utf8());
    }
    (folded, boundaries)
}

pub fn zoom_meeting_title(windows: &[WindowCandidate]) -> Option<String> {
    let mut best: Option<(String, i32)> = None;
    for w in windows {
        let raw = strip_decorations(&w.title);
        let (folded_raw, boundaries) = fold_with_boundaries(&raw);
        let Some((marker, pos)) = ZOOM_MARKERS.iter().find_map(|m| folded_raw.find(&fold(m)).map(|p| (*m, p))) else { continue };
        let marker_len = fold(marker).len();
        let Some(prefix) = boundaries.get(pos).copied().flatten().and_then(|end| raw.get(..end)) else { continue };
        let Some(suffix) = boundaries.get(pos + marker_len).copied().flatten().and_then(|start| raw.get(start..)) else { continue };
        let remainder = format!("{prefix} | {suffix}");
        let topic = parts(&remainder).into_iter().find(|p| !is_zoom_generic(p));
        let score = if topic.is_some() { 3 } else { 2 };
        if score > best.as_ref().map(|b| b.1).unwrap_or(0) {
            best = Some((topic.unwrap_or_else(|| marker.to_string()), score));
        }
    }
    best.map(|b| b.0)
}

fn is_zoom_generic(part: &str) -> bool {
    let f = fold(part);
    if ["", "zoom", "zoom workplace", "zoom.us"].contains(&f.as_str()) {
        return true;
    }
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    #[expect(clippy::expect_used, reason = "the pattern is a valid regex literal, exercised by this module's unit tests")]
    let re = RE.get_or_init(|| regex::Regex::new(r"^\d+\s*-?\s*min(ute)?s?$").expect("valid regex literal"));
    re.is_match(&f) || !f.chars().any(char::is_alphabetic)
}

// MARK: Navigateurs (Google Meet)

const BROWSER_NAMES: &[&str] = &[
    "google chrome",
    "chrome",
    "chromium",
    "safari",
    "microsoft edge",
    "edge",
    "arc",
    "firefox",
    "mozilla firefox",
    "brave",
    "brave browser",
    "opera",
    "vivaldi",
    "librewolf",
];

pub fn meet_tab_title(windows: &[WindowCandidate]) -> Option<String> {
    let mut best: Option<(String, i32)> = None;
    for w in foreground_first(windows) {
        let mut ps = parts(&strip_decorations(&w.title));
        if let Some(cut) = ps.iter().position(|p| BROWSER_NAMES.contains(&fold(p).as_str())) {
            ps.truncate(cut);
        }
        let mut is_meet = false;
        let mut rest: Vec<String> = vec![];
        for p in &ps {
            let f = fold(p);
            if f == "meet" || f == "google meet" {
                is_meet = true;
            } else if f.starts_with("meet:") || f.starts_with("google meet:") {
                is_meet = true;
                if let Some(i) = p.find(':') {
                    let topic = p[i + 1..].trim();
                    if !topic.is_empty() {
                        rest.push(topic.to_string());
                    }
                }
            } else if !is_meet_code(&f) {
                rest.push(p.clone());
            }
        }
        if !is_meet {
            continue;
        }
        let mut score = if rest.is_empty() { 2 } else { 4 };
        if w.is_focused {
            score += 1;
        }
        if score > best.as_ref().map(|b| b.1).unwrap_or(0) {
            best = Some((rest.first().cloned().unwrap_or_else(|| "Google Meet".into()), score));
        }
    }
    best.map(|b| b.0)
}

/// Code de réunion Meet : `abc-defg-hij`.
pub fn is_meet_code(folded: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    #[expect(clippy::expect_used, reason = "the pattern is a valid regex literal, exercised by this module's unit tests")]
    let re = RE.get_or_init(|| regex::Regex::new(r"^[a-z]{3}-[a-z]{4}-[a-z]{3}$").expect("valid regex literal"));
    re.is_match(folded)
}

// MARK: Par défaut

pub fn foreground_title(windows: &[WindowCandidate], app_names: &[&str]) -> Option<String> {
    let mut generic: Vec<String> = app_names.iter().map(|n| fold(n)).collect();
    generic.extend(["".into(), "untitled".into(), "sans titre".into()]);
    let mut ordered: Vec<&WindowCandidate> = windows.iter().filter(|w| w.is_focused).collect();
    ordered.extend(windows.iter().filter(|w| w.is_main && !w.is_focused));
    if ordered.is_empty() {
        ordered = windows.iter().collect();
    }
    for w in ordered {
        if let Some(first) = parts(&strip_decorations(&w.title)).into_iter().find(|p| !generic.contains(&fold(p))) {
            return Some(first);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_titles_preserve_original_unicode_boundaries() {
        for (title, expected) in [
            ("éZoom MeetingȺ", "é"),
            ("İZoom Meeting", "İ"),
            ("e\u{301}Zoom Meeting", "e\u{301}"),
            ("会議 Zoom Meeting 😀", "会議"),
            ("Zoom Meeting – Été 中", "Été 中"),
            ("Zoom Re\u{301}union – Été", "Été"),
        ] {
            assert_eq!(zoom_meeting_title(&[w(title, true, true)]).as_deref(), Some(expected), "{title}");
        }
    }

    fn w(title: &str, main: bool, focused: bool) -> WindowCandidate {
        WindowCandidate { title: title.into(), is_main: main, is_focused: focused }
    }
    fn app(id: &str, prefixes: &[&str]) -> WatchedApp {
        WatchedApp::new(id, id, prefixes)
    }

    #[test]
    fn familles() {
        assert_eq!(kind(&app("teams", &["teams-for-linux"])), Kind::Teams);
        assert_eq!(kind(&app("x", &["com.slack.Slack"])), Kind::Slack);
        assert_eq!(kind(&app("zoom", &["zoom"])), Kind::Zoom);
        assert_eq!(kind(&app("browser", &["chrome"])), Kind::Browser);
        assert_eq!(kind(&app("discord", &["discord"])), Kind::Other);
    }

    /// What Teams writes on its windows: the meeting's name, then the organisation and the account of a user who has several, then
    /// its own name. Another part comes first on those that go with the meeting's own.
    #[test]
    fn a_teams_meeting_goes_by_its_own_name() {
        for end in ["Microsoft Teams", "Acme | robin@acme.example | Microsoft Teams"] {
            let name = |titles: &[(&str, bool)]| {
                teams_title(&titles.iter().map(|(t, main)| w(&t.replace("…", end), *main, false)).collect::<Vec<_>>())
            };
            let main = ("Chat | Robin Lake | …", true);
            for title in [
                "Budget 2027 | …",
                "(3) Budget 2027 | …",
                "Budget 2027 | Microsoft Teams | …",
                "Budget 2027 | … | Pinned on top",
                " | Budget 2027 | …",
                "Meeting join | Budget 2027 | …",
                "Meeting compact view | Budget 2027 | …",
                "Meeting compact view | Budget 2027",
                "Shared content | Budget 2027 | …",
                "Captions | Budget 2027 | …",
                "Rejoindre la réunion | Budget 2027 | …",
                "Affichage compact de réunion | Budget 2027 | …",
                "Contenu partagé | Budget 2027 | …",
                "Sous-titres | Budget 2027 | …",
            ] {
                assert_eq!(name(&[(title, false), main]).as_deref(), Some("Budget 2027"), "{title}, {end}");
            }
            // The tab from which it was joined, and the one of the channels, called as the app in English.
            for tab in ["Réunions | …", "Teams | Weekly sync | …", "Équipes | Point hebdo | …"] {
                assert_eq!(name(&[("Budget 2027 | …", false), (tab, true)]).as_deref(), Some("Budget 2027"), "{tab}, {end}");
            }
            // A chat in a window of its own, in front, that has a meeting's name: the small window is surely a meeting's.
            assert_eq!(
                name(&[("Weekly sync | …", false), ("Meeting compact view | Budget 2027 | …", false), main]).as_deref(),
                Some("Budget 2027")
            );
            // Only the main window has tabs.
            for title in ["Copilot", "Teams | Budget"] {
                let small = format!("Meeting compact view | {title} | …");
                assert_eq!(name(&[(&small, false), main]).as_deref(), Some(title), "{title}, {end}");
            }
            // Neither a tab, nor whom one writes to there, nor what stands for a name, nor the organisation, nor a window that
            // nobody sees.
            for title in [
                "Calendar | …",
                "Calendrier | …",
                "Meet | …",
                "Réunions | …",
                "Teams | …",
                "Teams | Weekly sync | …",
                "Teams et canaux | Point hebdo | …",
                "Chat | Robin Lake | …",
                "(3) Conversation | Robin Lake | …",
                "Meeting join | …",
                "Meeting join | (No title) | …",
                "Rejoindre la réunion | (Sans titre) | …",
                "Microsoft Teams meeting | …",
                "Réunion instantanée | …",
                " | …",
                "…",
                "Teams NRC",
                // For a moment, until Teams has read the organisation's name: this one may be the meeting's or the organisation's.
                "Budget 2027 | robin@acme.example | Microsoft Teams",
            ] {
                assert_eq!(name(&[(title, false), ("Calendar | …", true)]), None, "{title}, {end}");
            }
            for title in [
                "Budget | Q3 | Paris",
                "Captions for everyone",
                "Join the budget meeting",
                "Microsoft Teams training",
                "Réunion avec Robin Lake",
                "Standup @ Berlin office",
                "standup@berlin",
                "Budget | standup@berlin",
                "Budget - other teams",
                "Migration - Teams",
                "Plan | Teams for Linux rollout | Budget",
                "Meeting | Budget",
                "Réunion | Budget",
                "Budget | Teams",
                "Plan | Teams | Budget",
                "Budget | robin@acme.example | Q3",
            ] {
                for before in ["", "Meeting compact view | "] {
                    assert_eq!(name(&[(&format!("{before}{title} | …"), false), main]).as_deref(), Some(title), "{before}…, {end}");
                }
            }
        }
        // The app after a dash, or not at all.
        for (title, name) in [
            ("Budget 2027 – Microsoft Teams", "Budget 2027"),
            ("Budget 2027 - Teams for Linux", "Budget 2027"),
            ("Budget - other teams", "Budget - other teams"),
            ("Meeting compact view | Migration - Teams", "Migration - Teams"),
            ("Budget | Q3 | Acme | robin@acme.example | Pinned on top", "Budget | Q3"),
        ] {
            assert_eq!(teams_title(&[w(title, false, false)]).as_deref(), Some(name), "{title}");
        }
    }

    #[test]
    fn titres() {
        assert_eq!(
            teams_title(&[w("Chat | Microsoft Teams", true, false), w("Daily CYGNE | Microsoft Teams", false, false)]),
            Some("Daily CYGNE".into())
        );
        assert_eq!(
            slack_huddle_title(&[w("Huddle : #equipe-flotte - Acme - Slack", false, false)]),
            Some("Huddle : #equipe-flotte".into())
        );
        assert_eq!(slack_huddle_title(&[w("#general - Acme - Slack", true, true)]), None);
        assert_eq!(zoom_meeting_title(&[w("Zoom Workplace", true, false), w("Daily – Zoom Meeting", false, true)]), Some("Daily".into()));
        assert_eq!(zoom_meeting_title(&[w("Réunion Zoom", false, true)]), Some("Réunion Zoom".into()));
        assert_eq!(meet_tab_title(&[w("Meet – Point hebdo - Google Chrome - Travail", true, true)]), Some("Point hebdo".into()));
        assert_eq!(meet_tab_title(&[w("Meet - abc-defg-hij - Chromium", true, true)]), Some("Google Meet".into()));
        assert_eq!(meet_tab_title(&[w("Boîte de réception - Mozilla Firefox", true, true)]), None);
        assert_eq!(foreground_title(&[w("(3) Discord | #général", true, true)], &["Discord", "discord"]), Some("#général".into()));
        assert_eq!(foreground_title(&[w("Discord", true, true)], &["Discord"]), None);
    }
}
