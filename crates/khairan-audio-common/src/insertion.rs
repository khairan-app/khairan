//! « Dicter ici » (`insert_text`, `docs/contracts.md` §2, #1085, D-037): writes a dictation where the cursor is, as if it
//! was typed on the keyboard.
//!
//! - The text goes to the window that was in front when the shortcut was released, and to no other.
//! - Nothing goes into a password field, nor into a field the system says nothing of.
//! - Never a line break nor a tab: in a chat a return sends, in a terminal it runs a command.
//! - The log holds an outcome and a count, never the text.
//!
//! The rules are those of the macOS sidecar (`TextInsertion.swift`), without its pasting: what the user asked to paste
//! is typed. What touches the system is behind [`InsertionSystem`], so that no test presses a key.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use khairan_protocol::{INSERT_TEXT_MAX_BYTES, InsertMode, InsertOutcome};

use crate::log;
use crate::media::Cancel;
use crate::protocol::Outgoing;

/// UTF-16 units typed at once: what is in front is looked at again before each piece.
const PIECE_UNITS: usize = 20;
/// Between two pieces.
const PIECE_GAP: Duration = Duration::from_millis(8);
/// How long the keys of the shortcut may stay down after its release, and the system has to say what the field is.
const READY_WAIT: Duration = Duration::from_secs(2);
/// Between two looks at what is waited for.
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// How long, and how often, the system is asked what the field is while the user speaks.
const ASK_FOR: Duration = Duration::from_secs(5);
const ASK_EVERY: Duration = Duration::from_millis(100);

/// What has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Password,
    /// Anything else: a text field, a page, a terminal.
    Other,
    /// The system does not say, or not yet, or a letter would not be written there: a menu or a button has the keyboard.
    Unknown,
}

/// The keyboard and the windows of a system.
pub trait InsertionSystem: Send + Sync {
    /// The window in front, by a number that no other one has.
    fn front(&self) -> Option<u64>;
    fn field(&self) -> Field;
    /// This program may type into `window`: Windows refuses it when only the window was opened as an administrator.
    fn may_type_into(&self, window: u64) -> bool;
    /// Ctrl, Alt, Shift or the Windows key is down.
    fn modifiers_down(&self) -> bool;
    /// Types `units` (UTF-16, whole characters); gives back how many the system took.
    fn type_text(&self, units: &[u16]) -> usize;
    /// The time on a clock that only goes forward.
    fn now(&self) -> Duration;
    fn pause(&self, how_long: Duration);
}

/// What the release of the shortcut found.
#[derive(Debug, Clone, Copy)]
struct Release {
    window: Option<u64>,
    /// The field was a password's.
    password: bool,
}

/// `text` in pieces of at most [`PIECE_UNITS`], never cut in a character.
fn pieces(text: &str) -> Vec<Vec<u16>> {
    let mut pieces: Vec<Vec<u16>> = Vec::new();
    for c in text.chars() {
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        match pieces.last_mut() {
            Some(piece) if piece.len() + units.len() <= PIECE_UNITS => piece.extend_from_slice(units),
            _ => pieces.push(units.to_vec()),
        }
    }
    pieces
}

/// Short enough, and no control character: U+2028 and U+2029 break a line too.
fn insertable(text: &str) -> bool {
    text.len() <= INSERT_TEXT_MAX_BYTES && !text.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

/// Why nothing more may go to `window` now.
fn refusal(system: &dyn InsertionSystem, window: u64, cancel: &Cancel) -> Option<InsertOutcome> {
    let deadline = system.now() + READY_WAIT;
    loop {
        // First: the answer may take a while, and the rest is about what is there once it came.
        let field = system.field();
        if cancel.is_cancelled() {
            return Some(InsertOutcome::Failed);
        }
        if system.front() != Some(window) {
            return Some(InsertOutcome::Moved);
        }
        if field == Field::Password {
            return Some(InsertOutcome::Protected);
        }
        if !system.may_type_into(window) {
            return Some(InsertOutcome::Denied);
        }
        // With a key of the shortcut still held, a letter would be a command.
        if field == Field::Other && !system.modifiers_down() {
            return None;
        }
        if system.now() >= deadline {
            return Some(InsertOutcome::Failed);
        }
        system.pause(LOOK_EVERY);
    }
}

/// Types `text` into the window of `release`.
fn insert(system: &dyn InsertionSystem, text: &str, release: Release, cancel: &Cancel) -> InsertOutcome {
    if !insertable(text) {
        return InsertOutcome::Failed;
    }
    if release.password {
        return InsertOutcome::Protected;
    }
    let Some(window) = release.window else { return InsertOutcome::Failed };
    for (i, piece) in pieces(text).iter().enumerate() {
        if i > 0 {
            system.pause(PIECE_GAP);
        }
        let (taken, why) = match refusal(system, window, cancel) {
            Some(why) => (0, why),
            None => (system.type_text(piece), InsertOutcome::Failed),
        };
        if taken < piece.len() {
            return if i == 0 && taken == 0 { why } else { InsertOutcome::Partial };
        }
    }
    InsertOutcome::Done
}

/// Work for the thread that types.
enum Job {
    /// Asks what the field is, without any use for the answer: some apps (the browsers) know it only a while after they
    /// were first asked, and the user is speaking meanwhile.
    Ask,
    /// The shortcut was released, with this window in front.
    Released(Option<u64>),
    Insert {
        id: String,
        text: String,
        cancel: Cancel,
    },
}

/// Asks what the field is until the system says it; gives back the job that came meanwhile, which ends the questions.
fn ask_meanwhile(system: &dyn InsertionSystem, jobs: &Receiver<Job>) -> Option<Job> {
    let deadline = system.now() + ASK_FOR;
    while system.field() == Field::Unknown && system.now() < deadline {
        system.pause(ASK_EVERY);
        if let Ok(job) = jobs.try_recv() {
            return Some(job);
        }
    }
    None
}

fn work(system: &dyn InsertionSystem, jobs: &Receiver<Job>, answer: &dyn Fn(Outgoing)) {
    let mut release = Release { window: None, password: false };
    let mut next = jobs.recv().ok();
    while let Some(job) = next.take() {
        match job {
            Job::Ask => next = ask_meanwhile(system, jobs),
            Job::Released(window) => release = Release { window, password: field_soon(system, window) == Field::Password },
            Job::Insert { id, text, cancel } => {
                let outcome = insert(system, &text, release, &cancel);
                answer(Outgoing::Inserted { id: id.clone(), outcome });
                log::info(&format!("dictation {id} inserted: {} ({} chars)", outcome.as_str(), text.chars().count()));
            }
        }
        next = next.or_else(|| jobs.recv().ok());
    }
}

/// What the field of `window` is, once the system says it or [`READY_WAIT`] has passed.
fn field_soon(system: &dyn InsertionSystem, window: Option<u64>) -> Field {
    let deadline = system.now() + READY_WAIT;
    loop {
        let field = system.field();
        // Another window came in front: the answer may be about it.
        if system.front() != window {
            return Field::Unknown;
        }
        if field != Field::Unknown || system.now() >= deadline {
            return field;
        }
        system.pause(LOOK_EVERY);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Recording,
    Released,
    /// Its text was given to the thread that types: a release serves once.
    Served,
}

struct CursorDictation {
    id: String,
    stage: Stage,
    cancel: Cancel,
}

/// The command loop's side: which dictation is meant for the cursor, and its text given once to a thread of its own,
/// so that `dictate_cancel` can stop the typing.
#[expect(missing_debug_implementations, reason = "holds the system and the answer behind traits that have no Debug")]
pub struct Insertions {
    system: Arc<dyn InsertionSystem>,
    answer: Arc<dyn Fn(Outgoing) + Send + Sync>,
    current: Option<CursorDictation>,
    /// Started with the first dictation for the cursor.
    worker: Option<Sender<Job>>,
}

impl Insertions {
    /// `answer` sends the `inserted` of each `insert_text`.
    pub fn new(system: Arc<dyn InsertionSystem>, answer: impl Fn(Outgoing) + Send + Sync + 'static) -> Insertions {
        Insertions { system, answer: Arc::new(answer), current: None, worker: None }
    }

    /// `dictate_start`: `insert` says that the text of dictation `id` is meant for the cursor.
    pub fn started(&mut self, id: &str, insert: bool) {
        self.current = insert.then(|| CursorDictation { id: id.into(), stage: Stage::Recording, cancel: Cancel::default() });
        if insert {
            self.give(Job::Ask);
        }
    }

    /// `dictate_stop`: what is in front now is what the text is meant for.
    pub fn released(&mut self, id: &str) {
        let Some(d) = self.current.as_mut().filter(|d| d.id == id && d.stage == Stage::Recording) else { return };
        d.stage = Stage::Released;
        let window = self.system.front();
        self.give(Job::Released(window));
    }

    /// `insert_text`: always answered, by `failed` when no release waits for `id`.
    pub fn insert(&mut self, id: &str, text: String, mode: Option<InsertMode>) {
        let given = match self.current.as_mut().filter(|d| d.id == id && d.stage == Stage::Released) {
            Some(d) if mode.is_some() => {
                d.stage = Stage::Served;
                let cancel = d.cancel.clone();
                self.give(Job::Insert { id: id.into(), text, cancel })
            }
            _ => false,
        };
        if !given {
            (self.answer)(Outgoing::Inserted { id: id.into(), outcome: InsertOutcome::Failed });
            log::warn(&format!("dictation {id} not inserted: nothing expects it"));
        }
    }

    /// `dictate_cancel`: its text is no longer wanted, even half typed.
    pub fn cancel(&mut self, id: &str) {
        let Some(d) = self.current.as_ref().filter(|d| d.id == id) else { return };
        d.cancel.cancel();
        if d.stage != Stage::Served {
            self.current = None;
        }
    }

    /// The end of the sidecar: nothing more is typed.
    pub fn stop(&mut self) {
        if let Some(d) = self.current.take() {
            d.cancel.cancel();
        }
    }

    /// `false` when there is no thread to do it.
    fn give(&mut self, job: Job) -> bool {
        if self.worker.is_none() {
            let (tx, jobs) = channel();
            let (system, answer) = (self.system.clone(), self.answer.clone());
            let spawned = std::thread::Builder::new().name("khairan.type".into()).spawn(move || work(&*system, &jobs, &*answer));
            match spawned {
                Ok(_) => self.worker = Some(tx),
                Err(e) => log::warn(&format!("typing unavailable: {e}")),
            }
        }
        self.worker.as_ref().is_some_and(|w| w.send(job).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, MutexGuard};

    use super::*;

    const TEXT: &str = "Relire le devis Hublot demain matin, puis le renvoyer.";
    const FRONT: u64 = 100;

    type Hook = Box<dyn FnMut(&mut State) + Send>;

    /// A computer that is only this: what is in front, and what was typed.
    struct State {
        front: Option<u64>,
        field: Field,
        /// How many times it was asked.
        asked: usize,
        refuses: bool,
        /// How many units it takes of each piece.
        takes: usize,
        /// How many looks at the modifiers find one held.
        held_looks: usize,
        typed: Vec<Vec<u16>>,
        clock: Duration,
        pauses: Vec<Duration>,
        on_type: Option<Hook>,
        on_pause: Option<Hook>,
    }

    struct Fake(Mutex<State>);

    impl Fake {
        fn new() -> Arc<Fake> {
            Arc::new(Fake(Mutex::new(State {
                front: Some(FRONT),
                field: Field::Other,
                asked: 0,
                refuses: false,
                takes: PIECE_UNITS,
                held_looks: 0,
                typed: vec![],
                clock: Duration::ZERO,
                pauses: vec![],
                on_type: None,
                on_pause: None,
            })))
        }

        fn state(&self) -> MutexGuard<'_, State> {
            self.0.lock().unwrap()
        }

        fn text(&self) -> String {
            String::from_utf16(&self.state().typed.concat()).unwrap()
        }

        fn pieces(&self) -> usize {
            self.state().typed.len()
        }
    }

    impl InsertionSystem for Fake {
        fn front(&self) -> Option<u64> {
            self.state().front
        }

        fn field(&self) -> Field {
            let mut s = self.state();
            s.asked += 1;
            s.field
        }

        fn may_type_into(&self, _: u64) -> bool {
            !self.state().refuses
        }

        fn modifiers_down(&self) -> bool {
            let mut s = self.state();
            let held = s.held_looks > 0;
            s.held_looks = s.held_looks.saturating_sub(1);
            held
        }

        fn type_text(&self, units: &[u16]) -> usize {
            let mut s = self.state();
            let taken = units.len().min(s.takes);
            if taken > 0 {
                s.typed.push(units[..taken].to_vec());
            }
            if let Some(mut hook) = s.on_type.take() {
                hook(&mut s);
                s.on_type = Some(hook);
            }
            taken
        }

        fn now(&self) -> Duration {
            self.state().clock
        }

        fn pause(&self, how_long: Duration) {
            let mut s = self.state();
            s.clock += how_long;
            s.pauses.push(how_long);
            if let Some(mut hook) = s.on_pause.take() {
                hook(&mut s);
                s.on_pause = Some(hook);
            }
        }
    }

    fn at_release() -> Release {
        Release { window: Some(FRONT), password: false }
    }

    fn inserted(system: &Fake, text: &str) -> InsertOutcome {
        insert(system, text, at_release(), &Cancel::default())
    }

    fn decoded(pieces: &[Vec<u16>]) -> Vec<String> {
        pieces.iter().map(|p| String::from_utf16(p).unwrap()).collect()
    }

    #[test]
    fn a_text_is_cut_in_pieces_and_never_in_a_character() {
        assert!(pieces("").is_empty());
        assert_eq!(decoded(&pieces("a")), ["a"]);
        let twenty = "a".repeat(20);
        assert_eq!(decoded(&pieces(&twenty)), [twenty.as_str()]);
        assert_eq!(decoded(&pieces(&format!("{twenty}b"))), [twenty.as_str(), "b"]);
        // Two units: it starts another piece.
        let nineteen = "a".repeat(19);
        assert_eq!(decoded(&pieces(&format!("{nineteen}👍"))), [nineteen.as_str(), "👍"]);

        let text = "Point « Cygne » à 9 h 👨‍👩‍👧 et 🇫🇷, déjà relu, puis on le renvoie à l’équipe.";
        let cut = pieces(text);
        assert!(cut.iter().all(|p| !p.is_empty() && p.len() <= 20));
        assert_eq!(decoded(&cut).concat(), text);
    }

    #[test]
    fn types_the_text_in_pieces() {
        let system = Fake::new();
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Done);
        assert_eq!(system.text(), TEXT);
        assert!(system.pieces() > 1);
        let pauses = system.state().pauses.len();
        assert_eq!(pauses, system.pieces() - 1, "a pause between two pieces");
    }

    #[test]
    fn never_types_a_line_break_a_tab_or_another_control_character() {
        let system = Fake::new();
        for character in ["\n", "\r", "\r\n", "\t", "\u{1b}", "\u{7f}", "\u{85}", "\u{2028}", "\u{2029}"] {
            assert_eq!(inserted(&system, &format!("avant{character}après")), InsertOutcome::Failed, "{character:?}");
        }
        assert_eq!(system.pieces(), 0);
        // The character that joins an emoji is none.
        assert_eq!(inserted(&system, "👨‍👩‍👧"), InsertOutcome::Done);
    }

    #[test]
    fn refuses_a_text_too_long_for_a_dictation() {
        let system = Fake::new();
        assert_eq!(inserted(&system, &"a".repeat(INSERT_TEXT_MAX_BYTES + 1)), InsertOutcome::Failed);
        assert_eq!(system.pieces(), 0);
    }

    #[test]
    fn nothing_is_typed_into_a_password_field() {
        let system = Fake::new();
        let release = Release { password: true, ..at_release() };
        assert_eq!(insert(&*system, TEXT, release, &Cancel::default()), InsertOutcome::Protected);
        system.state().field = Field::Password;
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Protected);
        // Whatever was in front, and whether it may be typed into.
        let nowhere = Release { window: None, password: true };
        assert_eq!(insert(&*system, TEXT, nowhere, &Cancel::default()), InsertOutcome::Protected);
        system.state().refuses = true;
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Protected);
        assert_eq!(system.pieces(), 0);
    }

    #[test]
    fn stops_when_a_password_field_comes_in_the_middle() {
        let system = Fake::new();
        system.state().on_type = Some(Box::new(|s| s.field = Field::Password));
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Partial);
        assert_eq!(system.pieces(), 1);
    }

    #[test]
    fn never_types_into_another_window() {
        let system = Fake::new();
        for front in [Some(200), None] {
            system.state().front = front;
            assert_eq!(inserted(&system, TEXT), InsertOutcome::Moved);
        }
        assert_eq!(system.pieces(), 0);

        system.state().front = Some(FRONT);
        system.state().on_type = Some(Box::new(|s| s.front = Some(200)));
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Partial);
        assert_eq!(system.pieces(), 1);
    }

    #[test]
    fn says_when_the_system_refuses_the_window() {
        let system = Fake::new();
        system.state().refuses = true;
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Denied);
        // Said at once, although nothing is known of the field there.
        system.state().field = Field::Unknown;
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Denied);
        assert_eq!(system.state().clock, Duration::ZERO);
        assert_eq!(system.pieces(), 0);
    }

    /// A browser says what its field is only a while after it was first asked.
    #[test]
    fn waits_to_know_what_the_field_is() {
        for (field, outcome, pieces) in [(Field::Other, InsertOutcome::Done, 3), (Field::Password, InsertOutcome::Protected, 0)] {
            let system = Fake::new();
            system.state().field = Field::Unknown;
            system.state().on_pause = Some(Box::new(move |s| {
                if s.clock >= Duration::from_millis(500) {
                    s.field = field;
                }
            }));
            assert_eq!(inserted(&system, TEXT), outcome);
            assert_eq!(system.pieces(), pieces);
        }
    }

    #[test]
    fn types_nothing_into_a_field_the_system_says_nothing_of() {
        let system = Fake::new();
        system.state().field = Field::Unknown;
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Failed);
        assert_eq!(system.pieces(), 0);
        let waited = system.state().clock.as_secs_f64();
        assert!((1.9..=2.1).contains(&waited), "{waited} s");
    }

    #[test]
    fn fails_when_nothing_was_in_front_at_the_release() {
        let system = Fake::new();
        let nowhere = Release { window: None, password: false };
        assert_eq!(insert(&*system, TEXT, nowhere, &Cancel::default()), InsertOutcome::Failed);
        assert_eq!(system.pieces(), 0);
    }

    #[test]
    fn waits_for_the_keys_of_the_shortcut_to_be_let_go() {
        let system = Fake::new();
        system.state().held_looks = 3;
        system.state().on_type = Some(Box::new(|s| assert_eq!(s.held_looks, 0)));
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Done);
        assert_eq!(system.text(), TEXT);
    }

    /// With Ctrl held, a letter would be a command.
    #[test]
    fn waits_too_for_a_key_held_in_the_middle() {
        let system = Fake::new();
        let mut held = false;
        system.state().on_type = Some(Box::new(move |s| {
            assert_eq!(s.held_looks, 0);
            if !std::mem::replace(&mut held, true) {
                s.held_looks = 3;
            }
        }));
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Done);
        assert_eq!(system.text(), TEXT);
    }

    /// A browser is slow to say what its field is: time enough to press Ctrl.
    #[test]
    fn waits_too_for_a_key_pressed_while_the_field_was_waited_for() {
        let system = Fake::new();
        system.state().field = Field::Unknown;
        system.state().on_pause = Some(Box::new(|s| {
            if s.field == Field::Unknown {
                (s.field, s.held_looks) = (Field::Other, 3);
            }
        }));
        system.state().on_type = Some(Box::new(|s| assert_eq!(s.held_looks, 0)));
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Done);
        assert_eq!(system.text(), TEXT);
    }

    #[test]
    fn gives_up_when_a_key_stays_down_for_two_seconds() {
        let system = Fake::new();
        system.state().held_looks = usize::MAX;
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Failed);
        assert_eq!(system.pieces(), 0);
        let waited = system.state().clock.as_secs_f64();
        assert!((1.9..=2.1).contains(&waited), "{waited} s");
    }

    #[test]
    fn a_window_that_came_while_the_keys_were_held_gets_nothing() {
        let system = Fake::new();
        system.state().held_looks = 2;
        system.state().on_pause = Some(Box::new(|s| s.front = Some(200)));
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Moved);
        assert_eq!(system.pieces(), 0);
    }

    #[test]
    fn a_cancel_stops_the_typing() {
        let system = Fake::new();
        let before = Cancel::default();
        before.cancel();
        assert_eq!(insert(&*system, TEXT, at_release(), &before), InsertOutcome::Failed);
        assert_eq!(system.pieces(), 0);

        let during = Cancel::default();
        let flag = during.clone();
        system.state().on_type = Some(Box::new(move |_| flag.cancel()));
        assert_eq!(insert(&*system, TEXT, at_release(), &during), InsertOutcome::Partial);
        assert_eq!(system.pieces(), 1);
    }

    #[test]
    fn says_when_the_system_takes_no_key() {
        let system = Fake::new();
        system.state().takes = 0;
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Failed);

        let system = Fake::new();
        system.state().on_type = Some(Box::new(|s| s.takes = 0));
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Partial);
        assert_eq!(system.text(), TEXT[..20]);

        // It took a part of the first piece only: something is there.
        let system = Fake::new();
        system.state().takes = 6;
        assert_eq!(inserted(&system, TEXT), InsertOutcome::Partial);
        assert_eq!(system.text(), TEXT[..6]);
    }

    /// The command loop's side, with what it answers.
    struct Loop {
        system: Arc<Fake>,
        insertions: Insertions,
        answers: Receiver<Outgoing>,
    }

    impl Loop {
        fn new() -> Loop {
            let system = Fake::new();
            let (tx, answers) = channel();
            let insertions = Insertions::new(system.clone(), move |m| tx.send(m).unwrap());
            Loop { system, insertions, answers }
        }

        fn dictate(&mut self, id: &str) {
            self.insertions.started(id, true);
            self.insertions.released(id);
        }

        fn insert(&mut self, id: &str, text: &str) {
            self.insertions.insert(id, text.into(), Some(InsertMode::Type));
        }

        /// Waits until the system was asked `times` what the field is.
        fn asked(&self, times: usize) {
            let since = std::time::Instant::now();
            while self.system.state().asked < times {
                assert!(since.elapsed() < Duration::from_secs(10), "asked {} times", self.system.state().asked);
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        /// The answer of `id`, the next one that comes.
        fn answer(&self, id: &str) -> InsertOutcome {
            match self.answers.recv_timeout(Duration::from_secs(10)).unwrap() {
                Outgoing::Inserted { id: of, outcome } => {
                    assert_eq!(of, id);
                    outcome
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn a_dictation_goes_to_the_window_of_its_release() {
        let mut l = Loop::new();
        l.dictate("d-1");
        l.insert("d-1", TEXT);
        assert_eq!(l.answer("d-1"), InsertOutcome::Done);
        assert_eq!(l.system.text(), TEXT);

        l.dictate("d-2");
        l.system.state().front = Some(200);
        l.insert("d-2", TEXT);
        assert_eq!(l.answer("d-2"), InsertOutcome::Moved);
        assert_eq!(l.system.text(), TEXT);
    }

    #[test]
    fn a_password_field_at_the_release_gets_nothing_later() {
        let mut l = Loop::new();
        l.system.state().field = Field::Password;
        l.dictate("d-1");
        // Asked as the dictation started, then at its release: what has the keyboard afterwards changes nothing.
        l.asked(2);
        l.system.state().field = Field::Other;
        l.insert("d-1", TEXT);
        assert_eq!(l.answer("d-1"), InsertOutcome::Protected);
        assert_eq!(l.system.pieces(), 0);
    }

    /// The user went to another window, on its password field, before the system said what the field of this one is.
    #[test]
    fn a_password_field_of_another_window_does_not_lose_the_text() {
        let system = Fake::new();
        system.state().field = Field::Unknown;
        system.state().on_pause = Some(Box::new(|s| (s.front, s.field) = (Some(200), Field::Password)));
        let (give, jobs) = channel();
        give.send(Job::Released(Some(FRONT))).unwrap();
        give.send(Job::Insert { id: "d-1".into(), text: TEXT.into(), cancel: Cancel::default() }).unwrap();
        drop(give);
        let (tell, told) = channel();
        work(&*system, &jobs, &|answer| tell.send(answer).unwrap());
        assert!(matches!(told.recv().unwrap(), Outgoing::Inserted { outcome: InsertOutcome::Moved, .. }));
        assert_eq!(system.pieces(), 0);
    }

    /// A browser names its window first, then its page, then the field.
    #[test]
    fn asks_what_the_field_is_while_the_user_speaks() {
        let (give, jobs) = channel();
        let silent = || {
            let system = Fake::new();
            system.state().field = Field::Unknown;
            system
        };
        // Until it is known.
        let system = silent();
        system.state().on_pause = Some(Box::new(|s| {
            if s.clock >= Duration::from_millis(500) {
                s.field = Field::Other;
            }
        }));
        assert!(ask_meanwhile(&*system, &jobs).is_none());
        assert_eq!(system.state().clock, Duration::from_millis(500));
        // For a while only, when the app never says.
        let system = silent();
        assert!(ask_meanwhile(&*system, &jobs).is_none());
        assert_eq!(system.state().clock, ASK_FOR);
        // Until there is something else to do.
        let system = silent();
        give.send(Job::Released(Some(FRONT))).unwrap();
        assert!(matches!(ask_meanwhile(&*system, &jobs), Some(Job::Released(Some(FRONT)))));
        assert_eq!(system.state().asked, 1);
    }

    #[test]
    fn the_release_ends_the_questions_asked_meanwhile() {
        let mut l = Loop::new();
        l.system.state().field = Field::Unknown;
        // No time passes between them: nothing else would end them.
        l.system.state().on_pause = Some(Box::new(|s| {
            if s.pauses.last() == Some(&ASK_EVERY) {
                s.clock = Duration::ZERO;
            }
        }));
        l.insertions.started("d-1", true);
        l.asked(5);
        l.insertions.released("d-1");
        l.insert("d-1", TEXT);
        assert_eq!(l.answer("d-1"), InsertOutcome::Failed);
    }

    #[test]
    fn every_insert_text_is_answered_and_a_release_serves_once() {
        let mut l = Loop::new();
        // Never dictated; for a note; not released; an unknown mode.
        l.insert("d-9", TEXT);
        assert_eq!(l.answer("d-9"), InsertOutcome::Failed);
        l.insertions.started("d-1", false);
        l.insertions.released("d-1");
        l.insert("d-1", TEXT);
        assert_eq!(l.answer("d-1"), InsertOutcome::Failed);
        l.insertions.started("d-2", true);
        l.insert("d-2", TEXT);
        assert_eq!(l.answer("d-2"), InsertOutcome::Failed);
        l.dictate("d-3");
        l.insertions.insert("d-3", TEXT.into(), None);
        assert_eq!(l.answer("d-3"), InsertOutcome::Failed);
        assert_eq!(l.system.pieces(), 0);

        l.dictate("d-4");
        l.insert("d-4", "Une fois.");
        assert_eq!(l.answer("d-4"), InsertOutcome::Done);
        l.insert("d-4", "Deux fois.");
        assert_eq!(l.answer("d-4"), InsertOutcome::Failed);
        assert_eq!(l.system.text(), "Une fois.");
    }

    /// There is no pasting here: a text that the user asked to paste is typed.
    #[test]
    fn a_text_to_paste_is_typed() {
        let mut l = Loop::new();
        l.dictate("d-1");
        l.insertions.insert("d-1", TEXT.into(), Some(InsertMode::Paste));
        assert_eq!(l.answer("d-1"), InsertOutcome::Done);
        assert_eq!(l.system.text(), TEXT);
    }

    #[test]
    fn a_cancelled_dictation_is_not_typed() {
        let mut l = Loop::new();
        l.dictate("d-1");
        l.insertions.cancel("d-1");
        l.insert("d-1", TEXT);
        assert_eq!(l.answer("d-1"), InsertOutcome::Failed);
        assert_eq!(l.system.pieces(), 0);

        // Another one than the dictation cancelled goes on.
        l.dictate("d-2");
        l.insertions.cancel("d-1");
        l.insert("d-2", TEXT);
        assert_eq!(l.answer("d-2"), InsertOutcome::Done);
    }

    #[test]
    fn a_cancel_or_the_end_of_the_sidecar_stops_the_typing() {
        let ways: [fn(&mut Insertions); 2] = [|i| i.cancel("d-1"), Insertions::stop];
        for stop in ways {
            let mut l = Loop::new();
            let (typing, first) = channel();
            let (go_on, stopped) = channel::<()>();
            let mut started = false;
            l.system.state().on_type = Some(Box::new(move |_| {
                if !std::mem::replace(&mut started, true) {
                    typing.send(()).unwrap();
                    stopped.recv_timeout(Duration::from_secs(10)).unwrap();
                }
            }));
            l.dictate("d-1");
            l.insert("d-1", TEXT);
            first.recv_timeout(Duration::from_secs(10)).unwrap();
            stop(&mut l.insertions);
            go_on.send(()).unwrap();
            assert_eq!(l.answer("d-1"), InsertOutcome::Partial);
            assert_eq!(l.system.pieces(), 1);
        }
    }
}
