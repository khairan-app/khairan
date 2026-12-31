//! A page per participant (issue #1035): the meetings a person was in, the actions they still
//! owe and the decisions of those meetings, gathered from what Khairan already stores (calendar
//! guests, named speakers, action owners). No AI call, no lookup elsewhere (no photo, contact or
//! company), nothing sent: the page stays on the computer, so it lists confidential meetings too,
//! and `steno mcp` never reads it. A person is a name compared without case, accents and
//! punctuation (`text::normalize`); the user merges two spellings of the same person by hand.

use super::Core;
use crate::db::{NameSeen, Role};
use crate::events::CoreEvent;
use crate::model::{Action, Person, PersonMeeting, PersonRef, PersonSpelling, PersonSummary};
use crate::text::normalize;
use anyhow::{Result, bail};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// Characters of a name or key given to the person commands.
const MAX_PERSON_CHARS: usize = 200;
/// People `find_people` gives at most.
const MAX_FOUND: usize = 20;

/// The key a name is compared by: lowercase, without accents, punctuation as spaces.
pub(super) fn name_key(name: &str) -> String {
    normalize(name)
}

/// A speaker label of the transcript (« Moi », « Eux », « Salle », « Eux-3 »), not a person.
pub(super) fn is_speaker_label(name: &str) -> bool {
    matches!(name, "Moi" | "Eux" | "Salle")
        || name.strip_prefix("Eux-").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// The key of a name or key received by a command: refused when too long, `None` when nothing is
/// left once normalized.
fn given_key(s: &str) -> Result<Option<String>> {
    let line = crate::inbound::text::checked_line("name", s, MAX_PERSON_CHARS)?;
    let key = name_key(&line);
    Ok((!key.is_empty()).then_some(key))
}

/// Every person of the meetings, from the names seen and the merges.
pub(super) struct People {
    merges: HashMap<String, String>,
    /// Names seen, with their key, most recent meeting first.
    seen: Vec<(String, NameSeen)>,
}

/// One person's spellings and where they were seen.
#[derive(Default)]
pub(super) struct Found<'a> {
    /// Per spelling key: per exact form, the meetings where it was seen (most recent first).
    pub(super) forms: HashMap<&'a str, Vec<(&'a str, Vec<&'a str>)>>,
    /// Meetings in the order seen (most recent first), with the roles.
    pub(super) meetings: Vec<(&'a str, BTreeSet<Role>)>,
    actions: Vec<i64>,
}

impl<'a> Found<'a> {
    fn add(&mut self, key: &'a str, n: &'a NameSeen) {
        let forms = self.forms.entry(key).or_default();
        match forms.iter_mut().find(|(form, _)| *form == n.name) {
            Some((_, ms)) if !ms.contains(&n.meeting_id.as_str()) => ms.push(&n.meeting_id),
            Some(_) => {}
            None => forms.push((&n.name, vec![&n.meeting_id])),
        }
        match self.meetings.iter_mut().find(|(m, _)| *m == n.meeting_id) {
            Some((_, roles)) => {
                roles.insert(n.role);
            }
            None => self.meetings.push((&n.meeting_id, BTreeSet::from([n.role]))),
        }
        if let Some(id) = n.action_id.filter(|id| !self.actions.contains(id)) {
            self.actions.push(id);
        }
    }

    /// The form of `key` seen in the most meetings, the most recently seen one on a tie.
    fn form(&self, key: &str) -> Option<&'a str> {
        let forms = self.forms.get(key)?;
        // `forms` is in the order first seen, most recent meeting first: the first maximum wins.
        let mut best: Option<(&'a str, usize)> = None;
        for (form, ms) in forms {
            if best.is_none_or(|(_, n)| ms.len() > n) {
                best = Some((form, ms.len()));
            }
        }
        best.map(|(f, _)| f)
    }

    /// Meetings of the spelling `key`.
    fn key_meetings(&self, key: &str) -> usize {
        let mut ms: Vec<&str> = self.forms.get(key).into_iter().flatten().flat_map(|(_, ms)| ms.iter().copied()).collect();
        ms.sort_unstable();
        ms.dedup();
        ms.len()
    }

    /// The person's name: their own key's main form when it is still seen, otherwise that of the
    /// spelling seen in the most meetings.
    pub(super) fn name(&self, root: &str) -> String {
        if let Some(form) = self.form(root) {
            return form.to_string();
        }
        let mut keys: Vec<&&str> = self.forms.keys().collect();
        keys.sort_by_key(|k| (std::cmp::Reverse(self.key_meetings(k)), **k));
        keys.first().and_then(|k| self.form(k)).unwrap_or(root).to_string()
    }
}

impl People {
    /// The person a spelling key belongs to.
    fn root<'k>(&'k self, key: &'k str) -> &'k str {
        self.merges.get(key).map_or(key, String::as_str)
    }

    /// What is known of the person whose key is `root`.
    fn found(&self, root: &str) -> Found<'_> {
        let mut f = Found::default();
        for (key, n) in &self.seen {
            if self.root(key) == root {
                f.add(key, n);
            }
        }
        f
    }

    /// Every person seen, in the order of their most recent meeting.
    pub(super) fn all(&self) -> Vec<(&str, Found<'_>)> {
        let mut order: Vec<&str> = vec![];
        let mut by_root: HashMap<&str, Found<'_>> = HashMap::new();
        for (key, n) in &self.seen {
            let root = self.root(key);
            by_root
                .entry(root)
                .or_insert_with(|| {
                    order.push(root);
                    Found::default()
                })
                .add(key, n);
        }
        order.into_iter().filter_map(|r| by_root.remove(r).map(|f| (r, f))).collect()
    }
}

/// `true` when the action's due date (`YYYY-MM-DD…`) is before `today`.
fn is_late(a: &Action, today: &str) -> bool {
    a.due.as_deref().is_some_and(|d| {
        let day = d.get(..10).unwrap_or("");
        day.parse::<jiff::civil::Date>().is_ok() && day < today
    })
}

/// One person as the `@` menu scores them (#1116).
pub(super) struct MenuPerson {
    /// Their key (spellings merged).
    pub(super) root: String,
    pub(super) name: String,
    /// `normalize(name)`.
    pub(super) key: String,
    /// The keys of every spelling of theirs.
    pub(super) spellings: Vec<String>,
    /// When the most recent meeting they were seen in started.
    pub(super) date: Option<String>,
}

/// Every person, as the `@` menu and the person chips read them (`Core::people_index`).
pub(super) struct PeopleIndex {
    /// Most recently seen first.
    pub(super) menu: Vec<MenuPerson>,
    /// A spelling key → the key of the person it was merged into.
    merges: HashMap<String, String>,
    /// A person's key → their place in `menu`.
    by_root: HashMap<String, usize>,
}

impl PeopleIndex {
    /// The person a name or key belongs to (spellings merged into them); `None` when no meeting
    /// holds them.
    pub(super) fn locate(&self, key: &str) -> Option<&MenuPerson> {
        let key = name_key(key);
        let root = self.merges.get(&key).unwrap_or(&key);
        self.by_root.get(root).and_then(|&i| self.menu.get(i))
    }
}

impl Core {
    /// Every person, for the `@` menu and the person chips (`resolve_links`), most recently seen
    /// first. Typing after `@` asks for them at every key, and building them reads every name of
    /// every meeting (about 27 ms for 5,000 meetings): they are built once per state of what names
    /// are read from (`Db::people_generation`), so a burst of keys reads them once, and so does a
    /// note's autosave or a sentence of a meeting (#1147). A name added, renamed or merged here, or
    /// any write by another process, builds them again.
    pub(super) fn people_index(&self) -> Result<Arc<PeopleIndex>> {
        let generation = self.inner.db.people_generation()?;
        let mut cache = self.inner.menu_people.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((built_at, people)) = cache.as_ref()
            && *built_at == generation
        {
            return Ok(people.clone());
        }
        let people = self.people()?;
        let mut menu: Vec<MenuPerson> = people
            .all()
            .into_iter()
            .map(|(root, found)| {
                let name = found.name(root);
                MenuPerson {
                    root: root.to_string(),
                    key: normalize(&name),
                    name,
                    spellings: found.forms.keys().map(|k| (*k).to_string()).collect(),
                    // `all` only gives people seen in a meeting: the most recent one comes first.
                    date: found.meetings.first().map(|(m, _)| (*m).to_string()),
                }
            })
            .collect();
        // `date` holds the meeting's id until here.
        let ids: Vec<String> = menu.iter().filter_map(|p| p.date.clone()).collect();
        let started: HashMap<String, String> = self.inner.db.meetings_by_ids(&ids)?.into_iter().map(|m| (m.id, m.started_at)).collect();
        for p in &mut menu {
            p.date = p.date.take().and_then(|id| started.get(&id).cloned());
        }
        let by_root = menu.iter().enumerate().map(|(i, p)| (p.root.clone(), i)).collect();
        let index = Arc::new(PeopleIndex { menu, merges: people.merges, by_root });
        *cache = Some((generation, index.clone()));
        Ok(index)
    }

    pub(super) fn people(&self) -> Result<People> {
        let db = &self.inner.db;
        let seen = db
            .names_seen(None)?
            .into_iter()
            .filter(|n| !is_speaker_label(n.name.trim()))
            .filter_map(|n| {
                let key = name_key(&n.name);
                (!key.is_empty()).then_some((key, n))
            })
            .collect();
        Ok(People { merges: db.person_merges()?, seen })
    }

    /// The page of the person found by `key` (a key or a name, compared as a name is), or by the
    /// spelling merged into them; `None` when no meeting holds that name.
    ///
    /// # Errors
    ///
    /// Refused when `key` has more than 200 characters.
    pub fn person(&self, key: &str) -> Result<Option<Person>> {
        let Some(key) = given_key(key)? else { return Ok(None) };
        let people = self.people()?;
        let root = people.root(&key).to_string();
        let found = people.found(&root);
        if found.meetings.is_empty() {
            return Ok(None);
        }
        let mut keys: Vec<&str> = found.forms.keys().copied().collect();
        keys.sort_by_cached_key(|k| (*k != root, found.form(k).map(name_key), *k));
        let spellings = keys
            .into_iter()
            .map(|k| PersonSpelling { name: found.form(k).unwrap_or(k).to_string(), key: k.to_string(), merged: k != root })
            .collect();

        let db = &self.inner.db;
        let ids: Vec<String> = found.meetings.iter().map(|(m, _)| m.to_string()).collect();
        let roles: HashMap<&str, &BTreeSet<Role>> = found.meetings.iter().map(|(m, r)| (*m, r)).collect();
        let meetings = db
            .meetings_by_ids(&ids)?
            .into_iter()
            .map(|meeting| {
                let roles = roles.get(meeting.id.as_str()).map(|r| r.iter().map(|r| r.as_str().to_string()).collect()).unwrap_or_default();
                PersonMeeting { meeting, roles }
            })
            .collect();
        let today = jiff::ZonedDateTime::now().strftime("%Y-%m-%d").to_string();
        let mut open_actions = db.open_actions_by_ids(&found.actions)?;
        // Stable: the late ones first, oldest due date first; the others keep their order.
        open_actions.sort_by_cached_key(|a| if is_late(a, &today) { (0, a.due.clone()) } else { (1, None) });
        Ok(Some(Person {
            name: found.name(&root),
            key: root,
            spellings,
            meetings,
            open_actions,
            decisions: db.decisions_of_meetings(&ids)?,
        }))
    }

    /// The people whose name (one of their spellings) contains `query`, compared as names are,
    /// most recently met first; at most 20. An empty query finds nobody.
    ///
    /// # Errors
    ///
    /// Refused when `query` has more than 200 characters.
    pub fn find_people(&self, query: &str) -> Result<Vec<PersonSummary>> {
        let Some(q) = given_key(query)? else { return Ok(vec![]) };
        let people = self.people()?;
        let mut out = vec![];
        for (root, found) in people.all() {
            if !found.forms.keys().any(|k| k.contains(&q)) {
                continue;
            }
            let (last, _) = found.meetings[0];
            out.push(PersonSummary {
                key: root.to_string(),
                name: found.name(root),
                meetings: i64::try_from(found.meetings.len())?,
                last_met: self.inner.db.get_meeting(last)?.map(|m| m.started_at).unwrap_or_default(),
            });
            if out.len() == MAX_FOUND {
                break;
            }
        }
        Ok(out)
    }

    /// The people of a meeting, as links to their page, in reading order (named as on their
    /// page).
    pub(crate) fn meeting_people(&self, meeting_id: &str) -> Result<Vec<PersonRef>> {
        // Most meetings name nobody: their page reads no other meeting.
        if !self.inner.db.names_seen(Some(meeting_id))?.iter().any(|n| !is_speaker_label(n.name.trim()) && !name_key(&n.name).is_empty()) {
            return Ok(vec![]);
        }
        let people = self.people()?;
        let mut roots: Vec<&str> = people.seen.iter().filter(|(_, n)| n.meeting_id == meeting_id).map(|(k, _)| people.root(k)).collect();
        roots.sort_unstable();
        roots.dedup();
        let mut out: Vec<PersonRef> = roots.into_iter().map(|r| PersonRef { key: r.to_string(), name: people.found(r).name(r) }).collect();
        out.sort_by_cached_key(|p| (name_key(&p.name), p.key.clone()));
        Ok(out)
    }

    /// The same person under two spellings: `other` (and every spelling merged into it) now
    /// belongs to the person `key`. Returns the page of `key`.
    ///
    /// # Errors
    ///
    /// Refused for a name of more than 200 characters, a person no meeting holds, or two names of
    /// the same person.
    pub fn merge_people(&self, key: &str, other: &str) -> Result<Person> {
        let (Some(key), Some(other)) = (given_key(key)?, given_key(other)?) else { bail!("personne introuvable") };
        let people = self.people()?;
        let (keep, merged) = (people.root(&key).to_string(), people.root(&other).to_string());
        if people.found(&keep).meetings.is_empty() || people.found(&merged).meetings.is_empty() {
            bail!("personne introuvable");
        }
        if keep == merged {
            bail!("c'est déjà la même personne");
        }
        self.inner.db.merge_people(&keep, &merged)?;
        self.inner.emit(CoreEvent::MeetingsChanged);
        self.person(&keep)?.ok_or_else(|| anyhow::anyhow!("personne introuvable"))
    }

    /// The spelling `key`, merged by hand into someone, is its own person again. Returns whether it
    /// was merged.
    ///
    /// # Errors
    ///
    /// Refused for a key of more than 200 characters.
    pub fn separate_person(&self, key: &str) -> Result<bool> {
        let Some(key) = given_key(key)? else { return Ok(false) };
        let separated = self.inner.db.separate_person(&key)?;
        if separated {
            self.inner.emit(CoreEvent::MeetingsChanged);
        }
        Ok(separated)
    }
}
