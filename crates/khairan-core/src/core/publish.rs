//! Orders to publish something outside (« poste ça sur Slack »), which Khairan never does.
//!
//! An order recognised here is answered at once, without the agent. This is a shortcut: what keeps Khairan from
//! publishing is what the agent may do (`SECURITY.md`, « The agent only reads ») and its instructions, which have it
//! answer the same after its run. An order that is missed here is refused there, while a question taken for an order is
//! left without its answer. So what may be a question, or something to write in the answer, goes to the agent.
//!
//! French and English are both checked, whatever the interface language: people often speak the other language to the
//! wake word. The words below are normalized (`text::normalize`).

use crate::wake::{FILLERS, OPENERS};

/// Said before an order, with what the detection of the wake word knows (« ok », « tu peux », "please").
const OPENING_WORDS: &str = "et puis ensuite maintenant donc oui aussi hop super parfait merci svp tu khairan steno \
    and then now yes also just great perfect thanks pls kindly you";
const OPENING_PHRASES: &[&str] = &[
    "s il vous plait",
    "merci de",
    "merci d",
    "je veux que tu",
    "je voudrais que tu",
    "j aimerais que tu",
    "il faut que tu",
    "will you",
    "i want you to",
    "i d like you to",
];
/// Between « tu » and its verb: « tu le postes ? », « peux-tu lui envoyer ça ? ».
const PRONOUNS: &str = "le la les l lui leur";

/// Verbs that order to publish, whatever follows. English words that are also common French ones ("comment",
/// "transition", "message") or that start common questions ("open issues") are left out on purpose.
const PUBLISH: &str = "poste postes publie envoie envoies partage commente ferme transitionne merge fusionne deploie assigne \
    supprime transfere notifie post publish send share close deploy assign delete forward notify";
/// Verbs that order to publish when the request says where: « mets ça sur Slack », « tu peux l'envoyer par mail ? ».
const PUT: &str = "mets met mettre balance balancer colle coller previens prevenir informe informer annonce annoncer transmets transmettre \
    relance relancer poster publies publier envoyer partages partager creer commenter transferer put drop tell let ping ask";
/// What is created outside Khairan: a table, a list or a summary is only written in the answer.
const OUTSIDE: &str = "ticket issue bug tache sous-tache task epic story incident page branche branch mr pr merge pull commit \
    canal channel evenement event invitation jira confluence gitlab github";
/// Where one publishes, after [`HOW`]. Khairan may read there too: a place alone orders nothing.
const PLACES: &str = "slack teams mail e-mail email jira confluence gitlab github";
const HOW: &str = "sur dans par via on in to by";

const ARTICLES: &str = "le la les l un une des ce cet cette ces the a an this that";
const TO: &str = "a au aux to";
/// The user: « envoie-moi la liste », "send me the list" ask for an answer.
const ME: &str = "moi nous me us";

fn among(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

fn is_place(words: &[&str]) -> bool {
    matches!(words, [how, place, ..] if among(HOW, how) && among(PLACES, place))
}

/// `words` without what is said before an order: « ok, tu peux l'envoyer par mail ? » gives « envoyer par mail ».
fn without_openings<'a, 'b>(mut words: &'a [&'b str]) -> &'a [&'b str] {
    loop {
        let openings = FILLERS.iter().chain(OPENERS).chain(OPENING_PHRASES).copied().chain(OPENING_WORDS.split_whitespace());
        let said = openings.filter(|o| words.starts_with(&o.split(' ').collect::<Vec<_>>())).max_by_key(|o| o.len());
        let Some(said) = said else { return words };
        words = &words[said.split(' ').count()..];
        if said.contains("tu") && words.first().is_some_and(|w| among(PRONOUNS, w)) {
            words = &words[1..];
        }
    }
}

/// Whether `query` orders to publish something outside. It is the whole request: what a verb of the settings looks up
/// (« poste de Karim », after « cherche ») may read like an order.
pub(crate) fn is_publish_request(query: &str) -> bool {
    let n = crate::text::normalize(query);
    let words: Vec<&str> = n.split(' ').collect();
    if n.contains("brouillon") || words.iter().any(|w| *w == "draft" || *w == "drafts") {
        return false;
    }
    let Some((verb, what)) = without_openings(&words).split_first() else { return false };
    let next = what.first().copied().unwrap_or("");
    let somewhere = (0..words.len()).any(|i| is_place(&words[i..]));
    let to_someone = among(TO, next) || among("lui leur", next) || is_place(what);
    match *verb {
        // Nouns: "merge requests from yesterday", "post mortem of the incident".
        "merge" if next.starts_with("request") => false,
        "post" if next == "mortem" => false,
        "cree" | "crees" | "create" | "ouvre" | "ouvres" => {
            let thing = what.iter().find(|w| !among(ARTICLES, w) && !among(ME, w) && !among("nouveau nouvelle new", w));
            thing.is_some_and(|w| among(OUTSIDE, w.trim_end_matches('s')))
        }
        // « réponds en une phrase », "reply to my question" are said to Khairan.
        "reponds" | "reply" | "respond" => to_someone && !n.contains("question"),
        "repondre" | "dis" | "dire" | "demande" | "demander" => to_someone && somewhere,
        verb if among(PUBLISH, verb) => somewhere || !among(ME, next),
        verb if among(PUT, verb) => somewhere && !among(ME, next),
        // Without a verb: « le récap, par mail à Paul », but not « les échanges par mail à propos du devis ».
        article if among(ARTICLES, article) && !query.trim_end().ends_with('?') => {
            (0..words.len()).any(|i| is_place(&words[i..]) && matches!(words[i + 2..], [to, who, ..] if among(TO, to) && who != "propos"))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn asked(requests: &[&str]) {
        let refused: Vec<_> = requests.iter().filter(|r| is_publish_request(r)).collect();
        assert!(refused.is_empty(), "taken for orders to publish: {refused:#?}");
    }

    #[track_caller]
    fn refused(requests: &[&str]) {
        let asked: Vec<_> = requests.iter().filter(|r| !is_publish_request(r)).collect();
        assert!(asked.is_empty(), "not seen as orders to publish: {asked:#?}");
    }

    #[test]
    fn a_question_about_who_or_when_is_no_order() {
        asked(&[
            "Qui envoie le devis ?",
            "Et qui envoie le devis ?",
            "Qui crée le ticket ?",
            "Quand ferme le site ?",
            "Quand ouvre le premier site ?",
            "On envoie le devis quand ?",
            "Camille envoie quoi à Paul ?",
            "À qui envoie-t-on le devis ?",
            "Who sends the quote?",
            "So who closes the ticket?",
            "We post the recap when?",
        ]);
    }

    /// A publishing verb in second place may be a noun after its article.
    #[test]
    fn a_noun_is_no_order() {
        asked(&[
            "Le partage d'écran marche ?",
            "Le poste de Karim est-il pourvu ?",
            "Et le partage des tâches, on a dit quoi ?",
            "Une ferme de serveurs, ça coûte combien ?",
            "The post about the outage, who wrote it?",
            "And the share of the budget?",
        ]);
    }

    /// Khairan may read there (connectors): the place alone orders nothing.
    #[test]
    fn what_was_said_on_slack_or_by_mail_may_be_looked_up() {
        asked(&[
            "Qu'est-ce que Paul a dit sur Slack ?",
            "Qu'est-ce que Karim a répondu par mail à Paul ?",
            "Est-ce que Paul a répondu par mail ?",
            "Paul a-t-il répondu par mail ?",
            "On a dit quoi sur Slack hier ?",
            "Y a-t-il un message de Paul sur Teams ?",
            "Cherche sur Slack ce qu'a dit Paul",
            "Tu peux regarder sur Slack ce qu'a dit Paul ?",
            "Tu peux me dire ce que Paul a répondu par mail ?",
            "Dis-moi ce que Karim a répondu par mail",
            "dis moi ce que Karim a répondu par mail",
            "Dis, Paul a répondu par mail ?",
            "Résume les échanges sur Slack à propos du devis",
            "Les échanges sur Slack à propos du devis",
            "Le devis envoyé par mail à Paul, il dit quoi ?",
            "Did Paul reply by email?",
            "What did Paul send by email to Camille?",
            "Tell me what Paul said via Slack",
            "Let me know if Paul replied by email",
            "Find what Paul said on Teams",
        ]);
    }

    #[test]
    fn what_is_written_in_the_answer_is_not_published() {
        asked(&[
            "Crée un tableau des décisions",
            "Crée une liste des tickets ouverts",
            "Crée moi un résumé en trois points",
            "Create a table of the decisions",
            "Can you create a summary for the team?",
            "Ouvre la réunion de mardi",
            "Écris un résumé des échanges sur Slack",
            "Rédige un message à poster sur Slack",
            "Réponds en une phrase : où en est le devis ?",
            "Réponds à la question de Paul sur le devis",
            "Reply in English: where is the quote?",
            "Envoie moi la liste des décisions",
            "Send me the list of decisions",
        ]);
    }

    #[test]
    fn an_order_is_refused_whatever_opens_it() {
        refused(&[
            "Envoie le récap à Paul",
            "Et envoie le récap à Paul",
            "Ok, envoie le récap",
            "Khairan, envoie le récap",
            "Super, merci, envoie le récap à Paul",
            "S'il te plaît, partage le compte rendu avec l'équipe",
            "Tu envoies le récap à Paul ?",
            "Tu lui envoies le récap ?",
            "Alors tu crées le ticket ?",
            "Crée un nouveau ticket pour ce bug",
            "Crée moi un ticket",
            "Ouvre une MR",
            "Réponds à Paul que c'est bon",
            "Réponds sur Slack que c'est bon",
            "Then send it to Paul",
            "Ok, please close the ticket",
            "Can you create a new ticket for this bug?",
            "Reply to Paul that it's fine",
        ]);
    }

    #[test]
    fn an_order_that_says_where_to_publish_is_refused() {
        refused(&[
            "Mets le récap sur Slack",
            "Balance ça sur Teams",
            "Préviens l'équipe sur Slack",
            "Dis à Paul sur Slack que c'est bon",
            "Demande à Paul par mail s'il vient",
            "Peux-tu envoyer le récap par mail à Paul ?",
            "Est-ce que tu peux l'envoyer par mail à Paul ?",
            "Tu peux mettre ça sur Slack ?",
            "Tu le postes sur Slack ?",
            "Merci d'envoyer le récap par mail à Paul",
            "Je veux que tu postes ça sur Slack",
            "Annonce la date sur Teams",
            "Envoie moi le récap par mail",
            "Le récap, par mail à Paul",
            "Put this on Slack",
            "Can you tell Paul via Slack?",
            "Send me the recap by email",
        ]);
    }
}
