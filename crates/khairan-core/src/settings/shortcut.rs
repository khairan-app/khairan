//! Rules for the global shortcuts (`audio.shortcuts`, `docs/contracts.md` §4).
//!
//! Two forms are accepted: one or two different modifiers with exactly one other key
//! (`Ctrl+Alt+D`), or the same modifier twice (`Alt+Alt`, a double press, watched by the audio
//! sidecar). An empty text is a shortcut that is off. The UI copies these rules in TypeScript;
//! `fixtures/shortcuts/rules.json` keeps the two identical.

use super::Shortcuts;

/// A modifier key. Left and right sides are the same modifier. The order is the canonical one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Cmd,
    Fn,
}

impl Modifier {
    pub fn token(self) -> &'static str {
        match self {
            Modifier::Ctrl => "Ctrl",
            Modifier::Alt => "Alt",
            Modifier::Shift => "Shift",
            Modifier::Cmd => "Cmd",
            Modifier::Fn => "Fn",
        }
    }

    fn parse(part: &str) -> Option<Modifier> {
        match part.to_lowercase().as_str() {
            "ctrl" | "control" | "⌃" => Some(Modifier::Ctrl),
            "alt" | "option" | "opt" | "⌥" => Some(Modifier::Alt),
            "shift" | "⇧" => Some(Modifier::Shift),
            "cmd" | "command" | "meta" | "super" | "⌘" => Some(Modifier::Cmd),
            "fn" => Some(Modifier::Fn),
            _ => None,
        }
    }
}

/// What a shortcut text means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutKind {
    /// Empty text: the shortcut is off.
    Off,
    /// One or two modifiers (canonical order) and one other key.
    Keys { mods: Vec<Modifier>, key: String },
    /// The same modifier pressed twice.
    Double(Modifier),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutError {
    Invalid,
}

/// The rule, as macOS names the keys (translated at the boundaries by `i18n_messages`).
const RULE_MACOS: &str =
    "Un raccourci doit combiner une ou deux touches comme ⌃ ⌥ ⇧ ⌘ avec une autre touche, ou appuyer deux fois sur une touche comme ⌥ ou ⇧";
/// The rule, as Windows names the keys (`Cmd` is the Windows key there).
const RULE_WINDOWS: &str = "Un raccourci doit combiner une ou deux touches comme Ctrl, Alt, Maj ou Win avec une autre touche, ou appuyer deux fois sur une touche comme Alt ou Maj";
/// The rule, as Linux desktops name the keys (`Cmd` is Super there).
const RULE_LINUX: &str = "Un raccourci doit combiner une ou deux touches comme Ctrl, Alt, Maj ou Super avec une autre touche, ou appuyer deux fois sur une touche comme Alt ou Maj";

/// The rule's French text on the system `os` (`std::env::consts::OS`): the keys as that system
/// names them (#1121).
pub fn shortcut_rule(os: &str) -> &'static str {
    match os {
        "macos" => RULE_MACOS,
        "windows" => RULE_WINDOWS,
        _ => RULE_LINUX,
    }
}

impl ShortcutError {
    /// The French message on this system (translated at the boundaries by `i18n_messages`).
    pub fn message(&self) -> &'static str {
        match self {
            ShortcutError::Invalid => shortcut_rule(std::env::consts::OS),
        }
    }
}

impl ShortcutKind {
    /// A double press: watched by the audio sidecar, not by the global shortcut plugin.
    pub fn on_sidecar(&self) -> bool {
        matches!(self, ShortcutKind::Double(_))
    }

    /// The text in canonical form: modifiers in the order Ctrl, Alt, Shift, Cmd, Fn, then the key.
    pub fn canonical(&self) -> String {
        match self {
            ShortcutKind::Off => String::new(),
            ShortcutKind::Keys { mods, key } => {
                let mut parts: Vec<&str> = mods.iter().map(|m| m.token()).collect();
                parts.push(key);
                parts.join("+")
            }
            ShortcutKind::Double(m) => format!("{0}+{0}", m.token()),
        }
    }
}

/// The shortcuts and whether each one is held (active while the key is held): one line to add
/// an id.
pub const SHORTCUT_IDS: &[(&str, bool)] = &[
    ("toggle", false),
    ("aside", true),
    ("quick_note", false),
    ("mark", false),
    ("dictate", true),
    ("new_note", false),
    ("capture", false),
    ("dictate_here", true),
];

/// The French label of a shortcut, as the settings screen shows it (`i18n_messages` has the
/// English duplicate message for each). Every id of `SHORTCUT_IDS` has one.
pub fn shortcut_label(id: &str) -> &'static str {
    match id {
        "toggle" => "Démarrer / arrêter l’écoute",
        "aside" => "Aparté (maintenir)",
        "quick_note" => "Demande rapide",
        "mark" => "Marquer ce moment",
        "dictate" => "Dicter une note (maintenir)",
        "new_note" => "Nouvelle note",
        "capture" => "Capture rapide",
        "dictate_here" => "Dicter ici (maintenir)",
        other => unreachable!("shortcut {other} has no label"),
    }
}

pub fn parse_shortcut(text: &str) -> Result<ShortcutKind, ShortcutError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(ShortcutKind::Off);
    }
    let parts: Vec<&str> = text.split('+').map(str::trim).collect();
    if parts.iter().any(|p| p.is_empty()) {
        return Err(ShortcutError::Invalid);
    }
    let parsed: Vec<(Option<Modifier>, &str)> = parts.iter().map(|p| (Modifier::parse(p), *p)).collect();
    if let [(Some(a), _), (Some(b), _)] = parsed[..]
        && a == b
    {
        return Ok(ShortcutKind::Double(a));
    }
    let mut mods: Vec<Modifier> = parsed.iter().filter_map(|(m, _)| *m).collect();
    let others: Vec<&str> = parsed.iter().filter(|(m, _)| m.is_none()).map(|(_, p)| *p).collect();
    let [key] = others[..] else { return Err(ShortcutError::Invalid) };
    mods.sort();
    let distinct = mods.windows(2).all(|w| w[0] != w[1]);
    if mods.is_empty() || mods.len() > 2 || !distinct || mods.contains(&Modifier::Fn) {
        return Err(ShortcutError::Invalid);
    }
    Ok(ShortcutKind::Keys { mods, key: normalize_key(key) })
}

/// A single character is uppercased; a name keeps its letters with the first one uppercased.
fn normalize_key(key: &str) -> String {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The double-press shortcuts the audio sidecar watches, in `SHORTCUT_IDS` order: only valid
/// values that are `on_sidecar()`, in canonical form. The other forms stay with the app.
pub fn sidecar_bindings(sc: &Shortcuts) -> Vec<khairan_protocol::HotkeyBinding> {
    SHORTCUT_IDS
        .iter()
        .filter_map(|(id, hold)| {
            let kind = parse_shortcut(sc.get(id)?).ok()?;
            kind.on_sidecar().then(|| khairan_protocol::HotkeyBinding { id: (*id).into(), keys: kind.canonical(), hold: *hold })
        })
        .collect()
}

impl Shortcuts {
    /// The text of the shortcut `id` (one of `SHORTCUT_IDS`).
    pub fn get(&self, id: &str) -> Option<&str> {
        match id {
            "toggle" => Some(&self.toggle),
            "aside" => Some(&self.aside),
            "quick_note" => Some(&self.quick_note),
            "mark" => Some(&self.mark),
            "dictate" => Some(&self.dictate),
            "new_note" => Some(&self.new_note),
            "capture" => Some(&self.capture),
            "dictate_here" => Some(&self.dictate_here),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {

    /// The rule names the keys as each system does, in both languages (#1121).
    #[test]
    fn the_rule_names_the_keys_of_each_system() {
        let mac = shortcut_rule("macos");
        assert!(mac.contains("⌃ ⌥ ⇧ ⌘"), "{mac}");
        for (os, meta) in [("windows", "Win"), ("linux", "Super")] {
            let fr = shortcut_rule(os);
            assert!(fr.contains(&format!("Ctrl, Alt, Maj ou {meta}")) && fr.ends_with("comme Alt ou Maj"), "{fr}");
            assert!(!fr.contains(['⌃', '⌥', '⇧', '⌘']), "{fr}");
            let en = crate::i18n_messages::localize("en", fr);
            assert_eq!(
                en,
                format!(
                    "A shortcut must combine one or two keys such as Ctrl, Alt, Shift or {meta} with another key, or press a key such as Alt or Shift twice"
                )
            );
        }
        assert!(crate::i18n_messages::localize("en", mac).starts_with("A shortcut must combine one or two keys such as ⌃ ⌥ ⇧ ⌘"));
        assert_eq!(ShortcutError::Invalid.message(), shortcut_rule(std::env::consts::OS));
    }

    use super::*;

    #[test]
    fn rules_match_the_shared_fixture() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/shortcuts/rules.json");
        let cases: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert!(cases.len() >= 30);
        for case in cases {
            let text = case["text"].as_str().unwrap();
            let parsed = parse_shortcut(text);
            if case.get("error").is_some() {
                assert_eq!(parsed, Err(ShortcutError::Invalid), "{text:?} must be refused");
                continue;
            }
            let kind = parsed.unwrap_or_else(|_| panic!("{text:?} must be accepted"));
            let expected = match case["kind"].as_str().unwrap() {
                "off" => matches!(kind, ShortcutKind::Off),
                "keys" => matches!(kind, ShortcutKind::Keys { .. }),
                "double" => matches!(kind, ShortcutKind::Double(_)),
                other => panic!("unknown kind {other}"),
            };
            assert!(expected, "{text:?}: wrong kind {kind:?}");
            assert_eq!(kind.canonical(), case["canonical"].as_str().unwrap(), "{text:?}");
        }
    }

    #[test]
    fn sidecar_bindings_lists_only_double_presses() {
        let sc = Shortcuts {
            aside: "Alt+Alt".into(),
            toggle: "Shift+Shift".into(),
            mark: "Ctrl+Alt+M".into(),
            quick_note: "S".into(),
            dictate: "Ctrl+Alt+D".into(),
            new_note: "Ctrl+Alt+J".into(),
            capture: "Ctrl+Alt+C".into(),
            dictate_here: "Cmd+Cmd".into(),
        };
        let b = |id: &str, keys: &str, hold| khairan_protocol::HotkeyBinding { id: id.into(), keys: keys.into(), hold };
        assert_eq!(
            sidecar_bindings(&sc),
            vec![b("toggle", "Shift+Shift", false), b("aside", "Alt+Alt", true), b("dictate_here", "Cmd+Cmd", true)]
        );
    }

    #[test]
    fn sidecar_forms() {
        assert!(parse_shortcut("Alt+Alt").unwrap().on_sidecar());
        assert!(!parse_shortcut("Ctrl+Alt+S").unwrap().on_sidecar());
        assert!(!parse_shortcut("").unwrap().on_sidecar());
    }

    #[test]
    fn every_id_has_a_label() {
        for (id, _) in SHORTCUT_IDS {
            assert!(!shortcut_label(id).is_empty(), "{id}");
        }
    }

    #[test]
    fn ids_are_all_readable() {
        let s = Shortcuts::default();
        for (id, _) in SHORTCUT_IDS {
            assert!(s.get(id).is_some(), "{id}");
        }
        assert_eq!(s.get("nope"), None);
    }
}
