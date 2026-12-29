//! What the sidecar tells the user (`error.message`), in French, the source language: the core
//! translates them by pattern (`steno-core`, `i18n_messages.rs`). Most are the other sidecars'
//! wording, so they are already translated; the new ones are added there.

/// `tap_failed` at `start`: no call app is watched.
pub const NO_WATCHED_APP: &str = "Aucune app de visio n'est surveillée : seul le micro est capté, pas le son des participants.";

/// `tap_failed` at `start`: none of the watched apps runs (the macOS sidecar's wording).
pub fn no_app_process(apps: &str) -> String {
    format!(
        "Aucun processus audio de {apps} : l'app n'est pas lancée ou n'a pas encore ouvert l'audio. Le micro est capté ; le son des participants le sera dès que {apps} apparaîtra."
    )
}

/// `tap_failed`: an app's capture could not be opened, retried later.
pub fn app_capture_failed(apps: &str, cause: &str) -> String {
    format!("Capture du son de {apps} impossible ({cause}). Nouvel essai en cours.")
}

/// `tap_failed`: the output device's capture could not be opened, retried later.
pub fn system_capture_failed(cause: &str) -> String {
    format!("Capture du son du système impossible ({cause}). Nouvel essai en cours.")
}

/// `output_captured`: the app's own capture stays silent while it plays, so the whole output is
/// captured instead (`fallback.rs`), as in every Teams call.
pub fn output_captured(app: &str) -> String {
    format!(
        "Windows ne laisse pas Khairan écouter {app} seul : tout ce que joue la même sortie audio est transcrit, notifications et autres apps comprises."
    )
}

/// `device_missing`: the chosen microphone is not plugged in. `None`: Windows does not know its name.
pub fn microphone_missing(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("Micro « {name} » introuvable : micro par défaut utilisé."),
        None => "Le micro choisi n'est pas branché : micro par défaut utilisé.".into(),
    }
}

/// Why a device could not be opened, when none is plugged in: Windows says « Element not found ».
pub const NO_MICROPHONE: &str = "aucun micro disponible";
pub const NO_OUTPUT: &str = "aucune sortie audio disponible";

/// `device_changed`: the microphone could not be opened, retried every 5 s.
pub fn microphone_failed(cause: &str) -> String {
    format!("Démarrage du micro impossible ({cause}). Nouvel essai toutes les 5 s.")
}

/// `wake_test_failed`: no microphone for the wake word test.
pub fn wake_test_microphone(cause: &str) -> String {
    format!("Micro indisponible pour le test : {cause}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The patterns the core translates: a change here needs the same change in
    /// `crates/khairan-core/src/i18n_messages.rs`.
    #[test]
    fn wording_matches_the_core_translations() {
        assert_eq!(
            no_app_process("Teams"),
            "Aucun processus audio de Teams : l'app n'est pas lancée ou n'a pas encore ouvert l'audio. Le micro est capté ; le son des participants le sera dès que Teams apparaîtra."
        );
        assert_eq!(
            app_capture_failed("Teams, Slack", "0x88890004"),
            "Capture du son de Teams, Slack impossible (0x88890004). Nouvel essai en cours."
        );
        assert_eq!(system_capture_failed("x"), "Capture du son du système impossible (x). Nouvel essai en cours.");
        assert_eq!(
            system_capture_failed(NO_OUTPUT),
            "Capture du son du système impossible (aucune sortie audio disponible). Nouvel essai en cours."
        );
        assert_eq!(microphone_missing(Some("Casque USB")), "Micro « Casque USB » introuvable : micro par défaut utilisé.");
        assert_eq!(microphone_missing(None), "Le micro choisi n'est pas branché : micro par défaut utilisé.");
        assert_eq!(microphone_failed("x"), "Démarrage du micro impossible (x). Nouvel essai toutes les 5 s.");
        assert_eq!(
            microphone_failed(NO_MICROPHONE),
            "Démarrage du micro impossible (aucun micro disponible). Nouvel essai toutes les 5 s."
        );
        assert_eq!(wake_test_microphone("x"), "Micro indisponible pour le test : x");
        assert!(output_captured("Teams").starts_with("Windows ne laisse pas Khairan écouter Teams seul"));
    }
}
