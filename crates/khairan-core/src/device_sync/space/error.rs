//! Why the online space cannot be used now, for the interface to say what to do.

use std::fmt;

/// What the user can do something about, or wait for. Anything else is a plain error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpaceError {
    /// The folder is not there: the drive is not running, or the folder was moved.
    Missing,
    /// What is needed is not on this computer yet, or cannot be read now.
    NotReady,
    /// The system does not let Khairan look at what the folder holds.
    Denied,
    /// The space of another group.
    OtherGroup,
    /// Written by a later version of Khairan.
    Later,
    /// Nothing can be written in the folder.
    Unwritable,
    /// Another Khairan writes there as this device: its data folder was copied on this very computer.
    Twice,
    /// No computer answered the one that joins.
    NoAnswer,
    /// The code was used already.
    CodeUsed,
    /// What answered is not the computer that shows the code.
    Impostor,
}

impl SpaceError {
    /// The one behind `e`, when it is one.
    pub(crate) fn of(e: &anyhow::Error) -> Option<SpaceError> {
        e.downcast_ref::<SpaceError>().copied()
    }
}

/// What the user reads.
impl fmt::Display for SpaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SpaceError::Missing => {
                "Le dossier de l'espace en ligne n'est pas accessible. Vérifiez que l'application de cet espace est lancée."
            }
            SpaceError::NotReady => "L'espace en ligne n'a pas encore envoyé tous ses fichiers à cet ordinateur.",
            SpaceError::Denied => {
                "Khairan n'a pas le droit de lire le dossier de l'espace en ligne. Sur un Mac, autorisez Khairan dans Réglages Système › Confidentialité et sécurité › Fichiers et dossiers."
            }
            SpaceError::OtherGroup => {
                "Ce dossier sert déjà à la synchronisation d'autres ordinateurs. Reliez plutôt cet ordinateur à l'un d'eux."
            }
            SpaceError::Later => "Ce dossier a été écrit par une version plus récente de Khairan. Mettez Khairan à jour.",
            SpaceError::Unwritable => "Khairan ne peut pas écrire dans le dossier de l'espace en ligne.",
            SpaceError::Twice => {
                "Une copie des données de Khairan se synchronise déjà au nom de cet ordinateur. Quittez la synchronisation dans l'une des deux."
            }
            SpaceError::NoAnswer => {
                "L'autre ordinateur n'a pas répondu. Vérifiez qu'il affiche encore le code, qu'il utilise le même dossier, et que les deux sont connectés à Internet."
            }
            SpaceError::CodeUsed => "Ce code a déjà servi. Faites-en un nouveau sur l'autre ordinateur.",
            SpaceError::Impostor => "La réponse ne vient pas de l'ordinateur qui affiche le code.",
        })
    }
}

impl std::error::Error for SpaceError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n_messages::localize;
    use anyhow::Context;

    #[test]
    fn the_reason_is_found_under_what_caused_it_and_said_in_both_languages() {
        let all = [
            SpaceError::Missing,
            SpaceError::NotReady,
            SpaceError::Denied,
            SpaceError::OtherGroup,
            SpaceError::Later,
            SpaceError::Unwritable,
            SpaceError::Twice,
            SpaceError::NoAnswer,
            SpaceError::CodeUsed,
            SpaceError::Impostor,
        ];
        for why in all {
            let e = Err::<(), _>(std::io::Error::other("disk full")).context(why).unwrap_err();
            assert_eq!((SpaceError::of(&e), e.to_string()), (Some(why), why.to_string()));
            let (fr, en) = (why.to_string(), localize("en", &why.to_string()));
            assert!(fr != en && !en.contains('é'), "{en}");
        }
        assert_eq!(SpaceError::of(&anyhow::anyhow!("other")), None);
    }
}
