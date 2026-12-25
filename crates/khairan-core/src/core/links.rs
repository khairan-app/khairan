//! References in notes (issue #1092), read side: what the `[[` / `@` autocomplete offers
//! (`find_link_targets`). Reads only; confidential targets are offered too, with their flag (the
//! note citing one becomes confidential, `db::links::spread`).

use super::Core;
use super::link_match::LinkQuery;
use crate::db::Candidate;
use crate::inbound::links::{MAX_LABEL, checked_link};
use crate::model::{LinkKind, LinkRef, LinkStatus, LinkTarget, ResolvedLink};
use crate::text::{normalize, truncate};
use anyhow::Result;
use std::cmp::{Ordering, Reverse};

/// Characters of a query.
const MAX_QUERY_CHARS: usize = 200;
/// Targets given when the caller does not say.
const DEFAULT_LIMIT: usize = 20;
/// Most targets given.
const MAX_LIMIT: usize = 50;
/// Most candidates read per kind: the database filters them by the query and ranks them as
/// [`Hit::cmp`] does (`db::links`), so the best 200 of each kind hold the 50 best of all, however
/// old they are.
const CANDIDATES_PER_KIND: usize = 200;
/// Characters of a note's title (and of an extract's first sentence, `db::links`).
pub(crate) const MAX_TITLE_CHARS: usize = 120;
/// Characters of any title given as a reference's label (an action's or a decision's text can be
/// long): its label, escaped, must fit in the scanners' [`MAX_LABEL`] bytes, or the reference
/// written is plain text. A character takes at most 4 bytes, and an escaped `\`, `[` or `]` 2.
pub(crate) const MAX_LABEL_CHARS: usize = 240;
const _: () = assert!(MAX_LABEL_CHARS * 4 <= MAX_LABEL);

/// A candidate that matched, with what ranks it.
struct Hit {
    /// Not in the project asked for (so `false` comes first), then the typos.
    first: (bool, u8),
    date: Option<jiff::Timestamp>,
    /// The normalized title.
    key: String,
    title: String,
    candidate: Candidate,
}

impl Hit {
    /// Same project first, exact matches before typos, most recent first (no date last), then by
    /// normalized title; the kind and the target make the order total.
    fn cmp(&self, other: &Hit) -> Ordering {
        (self.first, Reverse(self.date), &self.key, self.candidate.kind.as_str(), &self.candidate.target).cmp(&(
            other.first,
            Reverse(other.date),
            &other.key,
            other.candidate.kind.as_str(),
            &other.candidate.target,
        ))
    }
}

impl Core {
    /// What a note can cite whose title matches `query` (every word the start of a word of the
    /// title, one typo tolerated: `link_match`), ranked: the project `project_id` first, then exact
    /// matches, then the most recent. `kinds` defaults to every kind; `limit` to 20, within 1..=50.
    /// A person is found by their name or any spelling merged into them, and is never
    /// confidential.
    ///
    /// # Errors
    ///
    /// Refused when `query` has more than 200 characters.
    pub fn find_link_targets(
        &self,
        query: &str,
        kinds: Option<&[LinkKind]>,
        project_id: Option<i64>,
        limit: Option<usize>,
    ) -> Result<Vec<LinkTarget>> {
        let typed = crate::inbound::text::checked_line("query", query, MAX_QUERY_CHARS)?;
        let query = LinkQuery::new(&typed);
        let kinds: Vec<LinkKind> = LinkKind::ALL.into_iter().filter(|k| kinds.is_none_or(|ks| ks.contains(k))).collect();
        let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
        let lang = self.inner.lang();
        let db = &self.inner.db;

        let in_project = |c: &Candidate| {
            project_id.is_some_and(|p| c.project_id == Some(p) || (c.kind == LinkKind::Project && c.target == p.to_string()))
        };
        let mut hits: Vec<Hit> = Vec::new();
        for c in db.link_candidates(&kinds, CANDIDATES_PER_KIND, &typed, project_id, lang)? {
            let title = match c.kind {
                LinkKind::Note => {
                    // Neither a title nor any text: « Note du <date> ».
                    let title =
                        c.title.clone().unwrap_or_else(|| crate::export::dated_note_title(c.created_at.as_deref().unwrap_or(""), lang));
                    truncate(&title, MAX_TITLE_CHARS)
                }
                LinkKind::Meeting => crate::report::meeting_title_of(c.title.as_deref(), lang),
                LinkKind::Extract => c.title.clone().unwrap_or_else(|| crate::i18n::tr(lang, "Extrait", "Extract")),
                _ => c.title.clone().unwrap_or_default(),
            };
            // Matched by the database: a note on its stored title key, the others on their label.
            let Some(typos) = c.score else { continue };
            let key = normalize(&title);
            hits.push(Hit { first: (!in_project(&c), typos), date: timestamp(c.date.as_deref()), key, title, candidate: c });
        }
        if kinds.contains(&LinkKind::Person) {
            hits.extend(self.people_hits(&query, project_id.is_some())?);
        }

        hits.sort_unstable_by(Hit::cmp);
        hits.truncate(limit);
        let names = if hits.iter().any(|h| h.candidate.project_id.is_some()) { db.project_names()? } else { Default::default() };
        Ok(hits
            .into_iter()
            .map(|h| {
                let c = h.candidate;
                let meeting = matches!(c.kind, LinkKind::Extract | LinkKind::Action | LinkKind::Decision)
                    .then(|| crate::report::meeting_title_of(c.meeting.as_deref(), lang));
                LinkTarget {
                    kind: c.kind,
                    target: c.target,
                    title: truncate(&h.title, MAX_LABEL_CHARS),
                    date: c.date,
                    meeting,
                    project_id: c.project_id,
                    project: c.project_id.and_then(|p| names.get(&p).cloned()),
                    confidential: c.confidential,
                    wikilink: None,
                }
            })
            .collect())
    }

    /// [`Core::find_link_targets`] for the note `memo_id`: the notes of its linked folder come with
    /// the name a `[[Name]]` means them by, which the other tools of the folder read too.
    ///
    /// # Errors
    ///
    /// Those of [`Core::find_link_targets`].
    pub fn find_link_targets_for(
        &self,
        memo_id: Option<i64>,
        query: &str,
        kinds: Option<&[LinkKind]>,
        project_id: Option<i64>,
        limit: Option<usize>,
    ) -> Result<Vec<LinkTarget>> {
        let mut found = self.find_link_targets(query, kinds, project_id, limit)?;
        let Some(memo_id) = memo_id else { return Ok(found) };
        let id_of = |t: &LinkTarget| if t.kind == LinkKind::Note && !t.confidential { t.target.parse::<i64>().ok() } else { None };
        let notes: Vec<i64> = found.iter().filter_map(id_of).collect();
        let names = self.wikilink_names(memo_id, &notes)?;
        for t in &mut found {
            t.wikilink = id_of(t).and_then(|id| names.get(&id).cloned());
        }
        Ok(found)
    }

    /// The people whose name or one of whose spellings matches `query`, as hits (`out_of_project`:
    /// a project was asked for, which a person is never in).
    fn people_hits(&self, query: &LinkQuery, out_of_project: bool) -> Result<Vec<Hit>> {
        let people = self.people_index()?;
        Ok(people
            .menu
            .iter()
            .filter_map(|p| {
                let typos =
                    std::iter::once(p.key.as_str()).chain(p.spellings.iter().map(String::as_str)).filter_map(|k| query.score(k)).min()?;
                Some(Hit {
                    first: (out_of_project, typos),
                    date: timestamp(p.date.as_deref()),
                    key: p.key.clone(),
                    title: p.name.clone(),
                    candidate: Candidate {
                        kind: LinkKind::Person,
                        target: p.root.clone(),
                        title: None,
                        date: p.date.clone(),
                        meeting: None,
                        project_id: None,
                        confidential: false,
                        created_at: None,
                        score: None,
                    },
                })
            })
            .collect())
    }
}

/// Most references `resolve_links` takes at once.
const MAX_RESOLVED: usize = 500; // also written in the error message

impl Core {
    /// What each chip shows: the current title of every reference, in the order given. A target
    /// that is gone is `deleted` (it keeps the last confidentiality seen), an action or a decision
    /// a new summary replaced is `not_in_report` with its meeting, a person follows the merges. A
    /// reference that is not a valid one is `deleted`, never an error.
    ///
    /// # Errors
    ///
    /// Refused for more than 500 references.
    pub fn resolve_links(&self, links: &[LinkRef]) -> Result<Vec<ResolvedLink>> {
        if links.len() > MAX_RESOLVED {
            anyhow::bail!("trop de références à la fois (500 au plus)");
        }
        let lang = self.inner.lang();
        let db = &self.inner.db;
        let valid: Vec<LinkRef> = links.iter().filter(|r| checked_link(r)).cloned().collect();
        let mut found = db.lookup_links(&valid)?.into_iter();

        let mut resolved: Vec<ResolvedLink> = Vec::with_capacity(links.len());
        for r in links {
            let deleted = || ResolvedLink {
                kind: r.kind,
                target: r.target.clone(),
                status: LinkStatus::Deleted,
                title: None,
                date: None,
                meeting_id: None,
                segment_id: None,
                person_key: None,
                confidential: false,
                done: None,
            };
            resolved.push(if checked_link(r) { found.next().unwrap_or_else(deleted) } else { deleted() });
        }
        self.fill_people(&mut resolved)?;

        // The fallbacks of what has no title of its own, read in one query each.
        let untitled = |kind| resolved.iter().filter(move |l| l.kind == kind && l.status == LinkStatus::Found && l.title.is_none());
        let notes: Vec<i64> = untitled(LinkKind::Note).filter_map(|l| l.target.parse().ok()).collect();
        let sentences: Vec<i64> = untitled(LinkKind::Extract).filter_map(|l| l.segment_id).collect();
        let created = if notes.is_empty() { Default::default() } else { db.memo_created_ats(&notes)? };
        let texts = if sentences.is_empty() { Default::default() } else { db.sentence_texts(&sentences)? };
        for l in resolved.iter_mut().filter(|l| l.status == LinkStatus::Found) {
            match l.kind {
                LinkKind::Note => {
                    let title = l.title.take().unwrap_or_else(|| {
                        let at = l.target.parse().ok().and_then(|id: i64| created.get(&id));
                        crate::export::dated_note_title(at.map_or("", String::as_str), lang)
                    });
                    l.title = Some(truncate(&title, MAX_TITLE_CHARS));
                }
                LinkKind::Meeting => l.title = Some(crate::report::meeting_title_of(l.title.as_deref(), lang)),
                LinkKind::Extract if l.title.is_none() => {
                    let first = l.segment_id.and_then(|s| texts.get(&s)).map(|t| truncate(t, MAX_TITLE_CHARS)).filter(|t| !t.is_empty());
                    l.title = Some(first.unwrap_or_else(|| crate::i18n::tr(lang, "Extrait", "Extract")));
                }
                _ => {}
            }
            // What « Mettre à jour les titres » writes as the label: never longer than a picked one.
            if let Some(title) = l.title.as_mut().filter(|t| t.chars().count() > MAX_LABEL_CHARS) {
                *title = truncate(title, MAX_LABEL_CHARS);
            }
        }
        Ok(resolved)
    }

    /// Gives the valid people among `links` their name, key and last meeting (the database does
    /// not know them: they come from the names the meetings hold, merges applied).
    fn fill_people(&self, links: &mut [ResolvedLink]) -> Result<()> {
        let is_person = |l: &ResolvedLink| l.kind == LinkKind::Person && checked_link(&LinkRef { kind: l.kind, target: l.target.clone() });
        if !links.iter().any(is_person) {
            return Ok(());
        }
        // Read from the cache of the `@` menu: a note's autosave does not read every name again.
        let people = self.people_index()?;
        for l in links.iter_mut().filter(|l| is_person(l)) {
            if let Some(found) = people.locate(&l.target) {
                l.status = LinkStatus::Found;
                l.title = Some(found.name.clone());
                l.person_key = Some(found.root.clone());
                l.date = found.date.clone();
            }
        }
        Ok(())
    }
}

/// The instant of an RFC 3339 date, to compare dates written with different offsets.
fn timestamp(date: Option<&str>) -> Option<jiff::Timestamp> {
    date.and_then(khairan_protocol::parse_rfc3339).map(|d| d.timestamp())
}
