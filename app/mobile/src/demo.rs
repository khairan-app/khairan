//! Made-up notes, meetings and projects, to look at the app and measure it. Written once, in an
//! empty app, through the core's own functions.
//!
//! Only with the `demo` feature, and never in a release build: no build for users can hold it.

#[cfg(not(debug_assertions))]
compile_error!("the `demo` feature fills the app with made-up data: it cannot be in a release build");

use anyhow::Context;
use jiff::{ToSpan, ZonedDateTime as Zoned};
use khairan_core::core::Core;
use khairan_core::share::{self, ImportOptions};
use serde_json::{Value, json};
use std::io::Write;

const PHOTOS: [&[u8]; 3] =
    [include_bytes!("../demo/room-1.jpg"), include_bytes!("../demo/room-2.jpg"), include_bytes!("../demo/room-3.jpg")];

/// What a command of the core answers, as the page would have asked it.
fn ask(core: &Core, cmd: &str, args: Value) -> anyhow::Result<Value> {
    tauri::async_runtime::block_on(khairan_core::api::dispatch(core, cmd, args)).with_context(|| cmd.to_owned())
}

fn id(answer: &Value) -> anyhow::Result<i64> {
    answer["id"].as_i64().context("an id")
}

/// Fills an empty app; does nothing in one that holds a note.
pub(crate) fn fill(core: &Core) -> anyhow::Result<()> {
    if ask(core, "list_memo_summaries", json!({ "filter": { "limit": 1 } }))?["memos"].as_array().is_some_and(|m| !m.is_empty()) {
        return Ok(());
    }
    let project = |name: &str| ask(core, "create_project", json!({ "name": name })).and_then(|p| id(&p["project"]).or_else(|_| id(&p)));
    let (cygne, brindille, hublot) = (project("CYGNE")?, project("Brindille")?, project("Hublot")?);
    let folder =
        |name: &str, project: i64| ask(core, "create_memo_folder", json!({ "name": name, "projectId": project })).and_then(|f| id(&f));
    let (_, sheets, ideas) = (folder("Ateliers", brindille)?, folder("Fiches", brindille)?, folder("Idées", cygne)?);

    let now = Zoned::now();
    let daily = meeting(core, &daily(&now)?, Some(cygne))?;
    meeting(core, &review(&now)?, Some(brindille))?;
    meeting(core, &fleet(&now)?, None)?;

    let note = |title: &str, body: &str, more: Value| -> anyhow::Result<i64> {
        let mut args = json!({ "title": title, "body": body });
        if let (Some(args), Some(more)) = (args.as_object_mut(), more.as_object()) {
            args.extend(more.clone());
        }
        ask(core, "create_memo", args).and_then(|n| id(&n))
    };
    note("Liste pour le salon", "- [ ] Badges\n- [ ] Plan des stands\n- [x] Réserver le train", json!({}))?;
    note(
        "Préparer mon point individuel",
        "Ce que je veux dire en premier : le projet avance bien, mais il me manque du temps pour relire.",
        json!({ "confidential": true }),
    )?;
    note("Fiche partenaire", "Un export par jour, déposé avant 7 h.", json!({ "folderId": sheets }))?;
    let visit = note(
        "Visite des locaux Hublot",
        "Accueil au 2e étage. Badge à demander la veille, parking côté cour.",
        json!({ "projectId": hublot }),
    )?;
    let mut body = String::from("Accueil au 2e étage. Badge à demander la veille, parking côté cour.\n");
    for (n, photo) in PHOTOS.iter().enumerate() {
        let name = format!("salle-{}.jpg", n + 1);
        let file = ask(core, "add_memo_file", json!({ "memoId": visit, "name": name, "dataBase64": share::encode_base64(photo) }))?;
        body.push_str(&format!("\n![{name}](steno:file/{})\n", id(&file)?));
    }
    ask(core, "update_memo", json!({ "id": visit, "body": body }))?;
    ask(core, "set_memo_tags", json!({ "id": visit, "tags": ["visite"] }))?;
    let resume = note(
        "Idées pour la reprise",
        &format!(
            "Avant la mise en service de mardi :\n\nVoir [Daily CYGNE](steno:meeting/{daily}) pour le contexte.\n\n- [x] Importer par paquets de 500\n- [ ] Repartir du dernier paquet réussi\n- [ ] Prévenir le support"
        ),
        json!({ "folderId": ideas }),
    )?;
    ask(core, "set_memo_tags", json!({ "id": resume, "tags": ["idée"] }))?;
    let questions = note(
        "Questions pour l’atelier Brindille",
        "Qui valide les droits d’accès ?\nQuel format pour la première version de l’export ?",
        json!({ "projectId": brindille }),
    )?;
    ask(core, "set_memo_tags", json!({ "id": questions, "tags": ["à relire"] }))?;
    ask(core, "set_memo_pinned", json!({ "id": questions, "pinned": true }))?;

    #[cfg(feature = "demo-large")]
    {
        let line = "Avant la mise en service de mardi, repartir du dernier paquet réussi et **prévenir** le support.\n\n";
        for n in 1..=5000 {
            note(&format!("Relevé {n}"), "Une ligne de texte pour ce relevé.\n- [ ] Une case", json!({}))?;
        }
        let large = note("Un mégaoctet", &line.repeat(9_900), json!({}))?;
        ask(core, "set_memo_pinned", json!({ "id": large, "pinned": true }))?;
        meeting(core, &long(&now)?, None)?;
    }
    Ok(())
}

fn at(now: &Zoned, days: i64, hour: i8, minute: i8) -> anyhow::Result<Zoned> {
    Ok(now.checked_sub(days.days())?.with().hour(hour).minute(minute).second(0).subsec_nanosecond(0).build()?)
}

fn iso(at: &Zoned) -> String {
    at.timestamp().to_string()
}

fn due(now: &Zoned, days: i64) -> anyhow::Result<String> {
    Ok(now.checked_add(days.days())?.date().to_string())
}

/// Sentences one minute apart, from the start of the meeting.
fn said(start: &Zoned, lines: &[(&str, &str)]) -> anyhow::Result<Vec<Value>> {
    lines
        .iter()
        .enumerate()
        .map(|(n, (who, text))| {
            let minutes = i64::try_from(n)?;
            let from = 60.0 * f64::from(u32::try_from(n)?);
            Ok(json!({ "ts": iso(&start.checked_add(minutes.minutes())?), "t0": from, "t1": from + 20.0, "speaker": who, "text": text }))
        })
        .collect()
}

fn daily(now: &Zoned) -> anyhow::Result<Value> {
    // Early in the day, the meeting of the day before: a meeting is never in the future.
    let start = at(now, i64::from(now.hour() < 10), 9, 30)?;
    Ok(json!({
        "share_id": "6f0d4a52-0c3e-4b8e-9a53-1f0a6d1c0001",
        "title": "Daily CYGNE",
        "started_at": iso(&start),
        "ended_at": iso(&start.checked_add(17.minutes())?),
        "summary": { "markdown": "## En bref\n- La nouvelle page de réservation est prête, en relecture.\n- L’import des stations échoue encore quand le réseau est lent.\n- Mise en service prévue mardi.\n\n## Décisions\n- Importer les stations **par paquets de 500**, et repartir du dernier paquet réussi.\n" },
        "decisions": [{ "text": "Importer les stations par paquets de 500, et repartir du dernier paquet réussi." }],
        "actions": [
            { "owner": "Moi", "text": "Ajouter la reprise en cas d’erreur", "due": due(now, 3)?, "status": "open" },
            { "owner": "Eux-1", "text": "Prévenir le support de la date", "due": due(now, 2)?, "status": "done" },
            { "owner": "Moi", "text": "Vérifier le quota avec l’équipe plateforme", "status": "open" },
        ],
        "speakers": [{ "label": "Eux-1", "display_name": "Inès" }, { "label": "Eux-2", "display_name": "Thomas" }],
        "participants": [{ "name": "Inès" }, { "name": "Thomas" }],
        "segments": said(&start, &[
            ("Eux-1", "Bonjour à tous, on commence. Je partage le tableau de la semaine."),
            ("Moi", "La nouvelle page de réservation est prête, elle est en relecture."),
            ("Eux-2", "L’import échoue encore quand le réseau est lent. On charge tout d’un coup."),
            ("Moi", "On peut importer par paquets de 500, et repartir du dernier paquet réussi."),
            ("Eux-1", "D’accord, on part là-dessus pour la mise en service de mardi."),
            ("Eux-2", "Il faudra vérifier le quota avec l’équipe plateforme. Je peux préparer la demande."),
            ("Moi", "Je m’en occupe cet après-midi."),
        ])?,
        "chapters": [{ "segment": 0, "title": "Tour de table" }, { "segment": 2, "title": "Import des stations" }],
    }))
}

fn review(now: &Zoned) -> anyhow::Result<Value> {
    let start = at(now, 1, 14, 0)?;
    Ok(json!({
        "share_id": "6f0d4a52-0c3e-4b8e-9a53-1f0a6d1c0002",
        "title": "Revue de l’export Brindille",
        "started_at": iso(&start),
        "ended_at": iso(&start.checked_add(62.minutes())?),
        "summary": { "markdown": "## En bref\n- Un fichier par jour suffit pour démarrer.\n- Le partenaire veut un accès en lecture.\n" },
        "decisions": [{ "text": "L’export part en CSV, un fichier par jour." }],
        "actions": [{ "owner": "Eux-3", "text": "Rédiger la fiche de l’export", "due": due(now, 2)?, "status": "open" }],
        "speakers": [{ "label": "Eux-3", "display_name": "Sophie" }],
        "participants": [{ "name": "Sophie" }],
        "segments": said(&start, &[
            ("Eux-3", "On garde l’export en CSV pour la première version, on verra le reste ensuite."),
            ("Moi", "Le partenaire doit pouvoir lire, sans rien modifier."),
        ])?,
    }))
}

fn fleet(now: &Zoned) -> anyhow::Result<Value> {
    let start = at(now, 1, 11, 15)?;
    Ok(json!({
        "share_id": "6f0d4a52-0c3e-4b8e-9a53-1f0a6d1c0003",
        "title": "Point flotte",
        "started_at": iso(&start),
        "ended_at": iso(&start.checked_add(11.minutes())?),
        "summary": null,
        "decisions": [],
        "actions": [
            { "owner": "Eux-4", "text": "Réserver la salle du séminaire", "status": "open" },
            { "owner": "Moi", "text": "Envoyer les photos de la visite", "due": due(now, -1)?, "status": "open" },
        ],
        "speakers": [{ "label": "Eux-4", "display_name": "Karim" }],
        "participants": [{ "name": "Karim" }],
        "segments": said(&start, &[("Eux-4", "Je réserve la salle du séminaire dès que la date est fixée.")])?,
        "tags": ["incident"],
    }))
}

/// Three hours of talk, a sentence every five seconds.
#[cfg(feature = "demo-large")]
fn long(now: &Zoned) -> anyhow::Result<Value> {
    let start = at(now, 2, 9, 0)?;
    let segments = (0..2160_u32)
        .map(|n| {
            let from = f64::from(n) * 5.0;
            let who = ["Eux-1", "Moi", "Eux-2"][(n % 3) as usize];
            Ok(json!({
                "ts": iso(&start.checked_add((i64::from(n) * 5).seconds())?),
                "t0": from,
                "t1": from + 4.0,
                "speaker": who,
                "text": format!("Phrase {n} : on reprend le sujet de l’import des stations là où on l’avait laissé."),
            }))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(json!({
        "share_id": "6f0d4a52-0c3e-4b8e-9a53-1f0a6d1c0004",
        "title": "Séminaire de trois heures",
        "started_at": iso(&start),
        "ended_at": iso(&start.checked_add(180.minutes())?),
        "speakers": [{ "label": "Eux-1", "display_name": "Inès" }, { "label": "Eux-2", "display_name": "Thomas" }],
        "participants": [{ "name": "Inès" }],
        "actions": (1..=30)
            .map(|n| Ok(json!({ "owner": "Moi", "text": format!("Relire le relevé {n} de l’import des stations"), "due": due(now, n)?, "status": "open" })))
            .collect::<anyhow::Result<Vec<_>>>()?,
        "segments": segments,
    }))
}

/// Imports a meeting as a `.khairan` file received from someone (`docs/contracts.md`).
fn meeting(core: &Core, meeting: &Value, project_id: Option<i64>) -> anyhow::Result<String> {
    let share_id = meeting["share_id"].as_str().context("share_id")?;
    let manifest = json!({
        "format": "steno", "version": 1, "kind": "meeting", "exported_at": iso(&Zoned::now()), "app_version": "demo",
        "sender": null, "transcript": true, "meetings": [share_id],
    });
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let how = zip::write::SimpleFileOptions::default();
    for (name, content) in [("manifest.json".to_owned(), &manifest), (format!("meetings/{share_id}.json"), meeting)] {
        zip.start_file(name, how)?;
        zip.write_all(&serde_json::to_vec(content)?)?;
    }
    let bytes = zip.finish()?.into_inner();
    let options = ImportOptions { project_id, ..Default::default() };
    Ok(core.import_meeting_file(&bytes, None, &options)?.meeting_id)
}

#[cfg(all(test, not(feature = "demo-large")))]
mod tests {
    use super::*;
    use khairan_core::core::{CoreOptions, DeviceKind};

    #[test]
    fn the_app_is_filled_once() {
        let db = khairan_core::db::Db::open_in_memory().unwrap();
        let core = Core::new(db, CoreOptions { device: DeviceKind::Phone, ..Default::default() }).unwrap();
        fill(&core).unwrap();
        fill(&core).unwrap();
        let notes = ask(&core, "list_memo_summaries", json!({ "filter": { "limit": 200, "pinsFirst": true } })).unwrap();
        assert_eq!(notes["pinned"][0]["title"], "Questions pour l’atelier Brindille");
        assert_eq!(notes["memos"].as_array().unwrap().iter().filter(|m| m["title"] == "Liste pour le salon").count(), 1);
        let meetings = ask(&core, "list_meetings", json!({ "filter": {} })).unwrap();
        let daily = meetings.as_array().unwrap().iter().find(|m| m["title"] == "Daily CYGNE").unwrap();
        assert_eq!(daily["open_actions"], 2);
        assert!(!daily["project_id"].is_null());
    }
}
