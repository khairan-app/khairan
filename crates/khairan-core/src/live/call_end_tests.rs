//! The call-end notice (#1291). The decision is tested on a controlled clock: every instant is
//! given by the test, nothing sleeps.

use super::call_end::{CALL_END_DELAY, CallEndStep, CallEndWatch, CallSituation};
use super::*;
use crate::core::Core;
use crate::model::ROOM;

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// A listened meeting, watched (started from a call, not paused, setting on) or not.
fn situation(meeting: &str, watched: bool, call_active: bool) -> CallSituation<'_> {
    CallSituation { meeting: Some(meeting), watched, call_active }
}

// --- The decision -------------------------------------------------------------------------------

/// The call ends: the notice is due once the call has been over for the whole delay, and only once.
#[test]
fn the_notice_is_due_once_the_call_has_been_over_for_the_delay() {
    let t0 = Instant::now();
    let over = t0 + secs(5);
    let mut watch = CallEndWatch::default();
    assert_eq!(watch.observe(t0, situation("m1", true, true)), CallEndStep::Idle);
    assert_eq!(watch.observe(over, situation("m1", true, false)), CallEndStep::Idle);
    assert_eq!(
        watch.observe(over + CALL_END_DELAY - Duration::from_millis(1), situation("m1", true, false)),
        CallEndStep::Idle,
        "not before the delay"
    );
    assert_eq!(watch.observe(over + CALL_END_DELAY, situation("m1", true, false)), CallEndStep::Notify);
    assert_eq!(watch.observe(over + CALL_END_DELAY * 3, situation("m1", true, false)), CallEndStep::Idle, "once for this call");
}

/// The call comes back within the delay (dropped connection, change of room): nothing is given,
/// and a new end starts the delay again from its own instant.
#[test]
fn a_call_back_within_the_delay_cancels_the_notice() {
    let t0 = Instant::now();
    let mut watch = CallEndWatch::default();
    assert_eq!(watch.observe(t0, situation("m1", true, true)), CallEndStep::Idle);
    assert_eq!(watch.observe(t0 + secs(5), situation("m1", true, false)), CallEndStep::Idle);
    assert_eq!(watch.observe(t0 + secs(10), situation("m1", true, true)), CallEndStep::Idle, "back before any notice: nothing to withdraw");
    assert_eq!(watch.observe(t0 + secs(20), situation("m1", true, false)), CallEndStep::Idle);
    assert_eq!(
        watch.observe(t0 + secs(5) + CALL_END_DELAY, situation("m1", true, false)),
        CallEndStep::Idle,
        "the first end does not count"
    );
    assert_eq!(watch.observe(t0 + secs(20) + CALL_END_DELAY, situation("m1", true, false)), CallEndStep::Notify);
}

/// A second call, after the notice of the first one: the notice is withdrawn when it is back, and
/// the second end gives its own notice.
#[test]
fn a_second_call_gets_its_own_notice() {
    let t0 = Instant::now();
    let mut watch = CallEndWatch::default();
    watch.observe(t0, situation("m1", true, true));
    watch.observe(t0 + secs(1), situation("m1", true, false));
    assert_eq!(watch.observe(t0 + secs(1) + CALL_END_DELAY, situation("m1", true, false)), CallEndStep::Notify);
    let back = t0 + secs(60);
    assert_eq!(watch.observe(back, situation("m1", true, true)), CallEndStep::Withdraw, "the notice no longer holds");
    watch.observe(back + secs(1), situation("m1", true, false));
    assert_eq!(
        watch.observe(back + secs(1) + CALL_END_DELAY, situation("m1", true, false)),
        CallEndStep::Notify,
        "a second call, a second notice"
    );
}

/// A meeting that is not watched (in person, setting off) never gives the notice.
#[test]
fn a_meeting_that_is_not_watched_never_gives_the_notice() {
    let t0 = Instant::now();
    let mut watch = CallEndWatch::default();
    assert_eq!(watch.observe(t0, situation("m1", false, true)), CallEndStep::Idle);
    assert_eq!(watch.observe(t0 + secs(1), situation("m1", false, false)), CallEndStep::Idle);
    assert_eq!(watch.observe(t0 + secs(1) + CALL_END_DELAY * 2, situation("m1", false, false)), CallEndStep::Idle);
}

/// Listening stopped during the delay: nothing is given, and the next meeting starts its own watch.
#[test]
fn listening_stopped_during_the_delay_cancels_the_notice() {
    let t0 = Instant::now();
    let stopped = CallSituation { meeting: None, watched: false, call_active: false };
    let mut watch = CallEndWatch::default();
    watch.observe(t0, situation("m1", true, true));
    watch.observe(t0 + secs(1), situation("m1", true, false));
    assert_eq!(watch.observe(t0 + secs(10), stopped), CallEndStep::Idle);
    assert_eq!(watch.observe(t0 + secs(1) + CALL_END_DELAY * 2, stopped), CallEndStep::Idle);
    assert_eq!(watch.observe(t0 + secs(100), situation("m2", true, false)), CallEndStep::Idle, "m2 started from a call that was over");
    assert_eq!(
        watch.observe(t0 + secs(100) + CALL_END_DELAY * 2, situation("m2", true, false)),
        CallEndStep::Idle,
        "m2 never saw its call active"
    );
}

/// Listening stopped after the notice: the notice is withdrawn.
#[test]
fn listening_stopped_after_the_notice_withdraws_it() {
    let t0 = Instant::now();
    let stopped = CallSituation { meeting: None, watched: false, call_active: false };
    let mut watch = CallEndWatch::default();
    watch.observe(t0, situation("m1", true, true));
    watch.observe(t0 + secs(1), situation("m1", true, false));
    assert_eq!(watch.observe(t0 + secs(1) + CALL_END_DELAY, situation("m1", true, false)), CallEndStep::Notify);
    assert_eq!(watch.observe(t0 + secs(100), stopped), CallEndStep::Withdraw);
}

/// Paused during the delay: nothing is given, and the delay starts again when listening resumes.
#[test]
fn a_pause_during_the_delay_restarts_it_at_the_resume() {
    let t0 = Instant::now();
    let mut watch = CallEndWatch::default();
    watch.observe(t0, situation("m1", true, true));
    watch.observe(t0 + secs(1), situation("m1", true, false));
    assert_eq!(watch.observe(t0 + secs(10), situation("m1", false, false)), CallEndStep::Idle, "paused");
    let resumed = t0 + secs(20);
    assert_eq!(watch.observe(resumed, situation("m1", true, false)), CallEndStep::Idle);
    assert_eq!(
        watch.observe(t0 + secs(1) + CALL_END_DELAY, situation("m1", true, false)),
        CallEndStep::Idle,
        "the delay counts from the resume"
    );
    assert_eq!(watch.observe(resumed + CALL_END_DELAY, situation("m1", true, false)), CallEndStep::Notify);
}

/// The call ends while listening is paused: nothing is listened to, so nothing is given. Once
/// listening resumes, the notice is due after the delay.
#[test]
fn a_call_that_ends_while_paused_gives_the_notice_once_listening_resumes() {
    let t0 = Instant::now();
    let mut watch = CallEndWatch::default();
    watch.observe(t0, situation("m1", true, true));
    assert_eq!(watch.observe(t0 + secs(1), situation("m1", false, true)), CallEndStep::Idle, "paused, call still on");
    assert_eq!(watch.observe(t0 + secs(2), situation("m1", false, false)), CallEndStep::Idle, "paused, call over");
    assert_eq!(
        watch.observe(t0 + secs(2) + CALL_END_DELAY * 2, situation("m1", false, false)),
        CallEndStep::Idle,
        "nothing is listened to"
    );
    let resumed = t0 + secs(100);
    assert_eq!(watch.observe(resumed, situation("m1", true, false)), CallEndStep::Idle);
    assert_eq!(watch.observe(resumed + CALL_END_DELAY, situation("m1", true, false)), CallEndStep::Notify);
}

/// A pause after the notice does not repeat it for the same call.
#[test]
fn a_pause_after_the_notice_does_not_repeat_it() {
    let t0 = Instant::now();
    let mut watch = CallEndWatch::default();
    watch.observe(t0, situation("m1", true, true));
    watch.observe(t0 + secs(1), situation("m1", true, false));
    assert_eq!(watch.observe(t0 + secs(1) + CALL_END_DELAY, situation("m1", true, false)), CallEndStep::Notify);
    assert_eq!(watch.observe(t0 + secs(40), situation("m1", false, false)), CallEndStep::Idle);
    assert_eq!(watch.observe(t0 + secs(50), situation("m1", true, false)), CallEndStep::Idle, "the same call: one notice");
    assert_eq!(watch.observe(t0 + secs(100), situation("m1", true, false)), CallEndStep::Idle);
}

/// A meeting resumed while its call is already over: its call did not end while it was listened to.
#[test]
fn a_meeting_resumed_after_its_call_ended_gives_no_notice() {
    let t0 = Instant::now();
    let mut watch = CallEndWatch::default();
    assert_eq!(watch.observe(t0, situation("m1", true, false)), CallEndStep::Idle);
    assert_eq!(watch.observe(t0 + CALL_END_DELAY * 4, situation("m1", true, false)), CallEndStep::Idle);
}

// --- The session --------------------------------------------------------------------------------

/// A core where `zoom` is watched, the notice is on or off, and the interface speaks French.
fn core_with(call_end_notice: bool) -> Core {
    let core = Core::new(crate::db::Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let mut s = core.settings();
    s.profile.language = "fr".into();
    s.audio.call_end_notice = call_end_notice;
    for a in &mut s.audio.call_apps {
        if a.id == "zoom" {
            a.enabled = true;
        }
    }
    core.save_settings(s).unwrap();
    core
}

/// Ids of the notices the core announced since the last call.
fn notice_ids(events: &mut tokio::sync::broadcast::Receiver<CoreEvent>) -> Vec<u64> {
    std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|e| if let CoreEvent::CallEndNotify { notice, .. } = e { Some(notice) } else { None })
        .collect()
}

/// The id of the one notice announced since the last call.
fn one_notice(events: &mut tokio::sync::broadcast::Receiver<CoreEvent>) -> u64 {
    let ids = notice_ids(events);
    assert_eq!(ids.len(), 1, "one notice expected: {ids:?}");
    ids[0]
}

/// A meeting listened to, started from a `zoom` call that is on.
async fn listening_from_a_call(core: &Core) -> Session {
    let mut session = Session::new(core.inner.clone(), false);
    session.on_event(SidecarEvent::Call { active: true, app: "zoom".into(), title: Some("Weekly sync".into()) }).await;
    session.create_meeting(None, "inferred", Some("zoom".into()), None).await.unwrap();
    session
}

/// Far enough after `update_call_end` was last called for any end observed by then to be due.
fn well_after_the_delay() -> Instant {
    Instant::now() + CALL_END_DELAY * 2
}

/// The call ends: one notice, announced once, shown until it is withdrawn.
#[tokio::test]
async fn the_notice_is_announced_once_and_shown_on_the_live_screen() {
    let core = core_with(true);
    let mut events = core.subscribe();
    let mut session = listening_from_a_call(&core).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(Instant::now());
    assert!(!core.live_state().call_ended, "not before the delay");
    assert!(notice_ids(&mut events).is_empty());

    session.update_call_end(well_after_the_delay());
    assert!(core.live_state().call_ended);
    let announced: Vec<(u64, String, String)> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|e| if let CoreEvent::CallEndNotify { notice, title, body } = e { Some((notice, title, body)) } else { None })
        .collect();
    assert_eq!(announced.len(), 1, "{announced:?}");
    assert_eq!(announced[0].1, "L’appel est terminé. Khairan écoute toujours.");

    session.update_call_end(well_after_the_delay() + CALL_END_DELAY);
    assert!(notice_ids(&mut events).is_empty(), "announced once");
    assert!(core.live_state().call_ended, "shown until the user stops or closes it");
    assert!(core.live_state().meeting.is_some(), "listening goes on");
}

/// The meeting is named by the notice as the user named it while it was listened to.
#[tokio::test]
async fn the_notice_gives_the_title_typed_since_the_start() {
    let core = core_with(true);
    let mut session = listening_from_a_call(&core).await;
    let id = core.live_state().meeting.unwrap().id;
    core.rename_meeting(&id, "Revue Nova").unwrap();
    let mut events = core.subscribe();
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    let named = std::iter::from_fn(|| events.try_recv().ok())
        .find_map(|e| if let CoreEvent::CallEndNotify { body, .. } = e { Some(body) } else { None });
    assert_eq!(named.as_deref(), Some("Revue Nova"));
}

/// The call comes back before the notice: the message never shows.
#[tokio::test]
async fn a_call_back_within_the_delay_gives_no_notice() {
    let core = core_with(true);
    let mut events = core.subscribe();
    let mut session = listening_from_a_call(&core).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.on_event(SidecarEvent::Call { active: true, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    assert!(!core.live_state().call_ended);
    assert!(notice_ids(&mut events).is_empty());
}

/// The call comes back after the notice: the message goes, since it no longer holds.
#[tokio::test]
async fn the_message_goes_when_the_call_comes_back() {
    let core = core_with(true);
    let mut session = listening_from_a_call(&core).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    assert!(core.live_state().call_ended);
    session.on_event(SidecarEvent::Call { active: true, app: "zoom".into(), title: None }).await;
    assert!(!core.live_state().call_ended);
    assert!(core.live_state().meeting.is_some());
}

/// An in-person meeting never gives the notice, whatever the calls do.
#[tokio::test]
async fn an_in_person_meeting_never_gives_the_notice() {
    let core = core_with(true);
    let mut events = core.subscribe();
    let mut session = Session::new(core.inner.clone(), false);
    session.on_event(SidecarEvent::Call { active: true, app: "zoom".into(), title: None }).await;
    session.create_meeting(None, "user", Some(ROOM.to_string()), None).await.unwrap();
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    assert!(!core.live_state().call_ended);
    assert!(notice_ids(&mut events).is_empty());
}

/// With the setting off, a call that ends gives no notice.
#[tokio::test]
async fn the_setting_off_gives_no_notice() {
    let core = core_with(false);
    let mut events = core.subscribe();
    let mut session = listening_from_a_call(&core).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    assert!(!core.live_state().call_ended);
    assert!(notice_ids(&mut events).is_empty());
}

/// Listening stopped during the delay: the notice never comes.
#[tokio::test]
async fn listening_stopped_during_the_delay_gives_no_notice() {
    let core = core_with(true);
    let mut events = core.subscribe();
    let mut session = listening_from_a_call(&core).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.end_meeting().await.unwrap();
    session.update_call_end(well_after_the_delay());
    assert!(!core.live_state().call_ended);
    assert!(notice_ids(&mut events).is_empty());
}

/// Paused listening gives no notice, and resuming it starts the delay again.
#[tokio::test]
async fn paused_listening_gives_no_notice_until_it_resumes() {
    let core = core_with(true);
    let mut session = listening_from_a_call(&core).await;
    session.on_cmd(LiveCmd::Pause(true)).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    assert!(!core.live_state().call_ended, "paused");

    session.on_cmd(LiveCmd::Pause(false)).await;
    session.update_call_end(Instant::now());
    assert!(!core.live_state().call_ended, "the delay starts at the resume");
    session.update_call_end(well_after_the_delay());
    assert!(core.live_state().call_ended);
}

/// A notification from an earlier listening session does not stop the meeting listened to now.
#[tokio::test]
async fn a_late_click_on_an_old_notice_does_not_stop_another_meeting() {
    let core = core_with(true);
    let mut events = core.subscribe();
    let mut session = listening_from_a_call(&core).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    let first = one_notice(&mut events);
    session.end_meeting().await.unwrap();

    // The same session (the app's), listening to another meeting.
    session.on_event(SidecarEvent::Call { active: true, app: "zoom".into(), title: None }).await;
    session.create_meeting(None, "inferred", Some("zoom".into()), None).await.unwrap();
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    let second = one_notice(&mut events);
    assert_ne!(first, second);

    let (reply, answer) = oneshot::channel();
    session.on_cmd(LiveCmd::StopCallEnd { notice: first, reply }).await;
    assert!(!answer.await.unwrap().unwrap(), "an old notice stops nothing");
    assert!(core.live_state().meeting.is_some(), "the meeting listened to goes on");

    let (reply, answer) = oneshot::channel();
    session.on_cmd(LiveCmd::StopCallEnd { notice: second, reply }).await;
    assert!(answer.await.unwrap().unwrap(), "its own notice stops it");
    assert!(core.live_state().meeting.is_none());
}

/// Closing the message hides it on the Live screen and the island, but the notification's button
/// still stops listening.
#[tokio::test]
async fn closing_the_message_keeps_the_notice_for_its_button() {
    let core = core_with(true);
    let mut events = core.subscribe();
    let mut session = listening_from_a_call(&core).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    let notice = one_notice(&mut events);

    let (reply, answer) = oneshot::channel();
    session.on_cmd(LiveCmd::DismissCallEnd { reply }).await;
    answer.await.unwrap().unwrap();
    assert!(!core.live_state().call_ended);
    assert!(core.live_state().meeting.is_some(), "closing does not stop listening");

    let (reply, answer) = oneshot::channel();
    session.on_cmd(LiveCmd::StopCallEnd { notice, reply }).await;
    answer.await.unwrap().unwrap();
    assert!(core.live_state().meeting.is_none());
}

/// Paused after the notice: the message is hidden, shown again on resume since the user did not
/// close it, and no second notice is given. Its button still stops listening while paused.
#[tokio::test]
async fn the_message_is_hidden_while_paused_and_back_on_resume_with_no_second_notice() {
    let core = core_with(true);
    let mut events = core.subscribe();
    let mut session = listening_from_a_call(&core).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    let notice = one_notice(&mut events);
    assert!(core.live_state().call_ended);

    session.on_cmd(LiveCmd::Pause(true)).await;
    assert!(!core.live_state().call_ended, "paused: the message says the call is over, which is not what listening does");
    assert!(core.live_state().meeting.is_some(), "paused listening goes on");

    session.on_cmd(LiveCmd::Pause(false)).await;
    assert!(core.live_state().call_ended, "the message is back on resume");
    session.update_call_end(well_after_the_delay() + CALL_END_DELAY);
    assert!(notice_ids(&mut events).is_empty(), "no second notice");

    let (reply, answer) = oneshot::channel();
    session.on_cmd(LiveCmd::Pause(true)).await;
    session.on_cmd(LiveCmd::StopCallEnd { notice, reply }).await;
    answer.await.unwrap().unwrap();
    assert!(core.live_state().meeting.is_none(), "the button stops listening while paused");
}

/// The setting turned off removes the message; turned on again for the same call, it gives no new
/// notice.
#[tokio::test]
async fn turning_the_setting_off_removes_the_message_and_on_again_gives_no_new_notice() {
    let core = core_with(true);
    let mut events = core.subscribe();
    let mut session = listening_from_a_call(&core).await;
    session.on_event(SidecarEvent::Call { active: false, app: "zoom".into(), title: None }).await;
    session.update_call_end(well_after_the_delay());
    one_notice(&mut events);
    assert!(core.live_state().call_ended);

    let mut s = core.settings();
    s.audio.call_end_notice = false;
    core.save_settings(s).unwrap();
    session.on_cmd(LiveCmd::SettingsChanged).await;
    assert!(!core.live_state().call_ended, "the message goes with the setting");
    assert!(core.live_state().meeting.is_some(), "listening goes on");

    let mut s = core.settings();
    s.audio.call_end_notice = true;
    core.save_settings(s).unwrap();
    session.on_cmd(LiveCmd::SettingsChanged).await;
    session.update_call_end(well_after_the_delay() + CALL_END_DELAY);
    assert!(notice_ids(&mut events).is_empty(), "no new notice for the same call");
    assert!(!core.live_state().call_ended);
}

// --- The setting --------------------------------------------------------------------------------

/// Settings saved before the notice existed still load, and the notice is on for them.
#[test]
fn settings_saved_before_the_call_end_notice_turn_it_on() {
    let saved = serde_json::json!({ "audio": { "auto_detect_calls": true } });
    let audio: crate::settings::AudioSettings = serde_json::from_value(saved["audio"].clone()).unwrap();
    assert!(audio.call_end_notice);
    assert!(crate::settings::AudioSettings::default().call_end_notice);
}
