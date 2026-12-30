//! Audio endpoints, the part that does not call Windows: the protocol's `transport` from the
//! endpoint's bus and form factor, whether an output is a headset (echo cancellation is then
//! off), and which microphone a selection opens.
//!
//! `id` is the endpoint id (`{0.0.1.00000000}.{…}`), stable from one plug-in to the next, as
//! the Core Audio UID on macOS.

use khairan_protocol::AudioDevice;

/// `EndpointFormFactor` values (`PKEY_AudioEndpoint_FormFactor`).
pub mod form_factor {
    pub const REMOTE_NETWORK_DEVICE: u32 = 0;
    pub const SPEAKERS: u32 = 1;
    pub const LINE_LEVEL: u32 = 2;
    pub const HEADPHONES: u32 = 3;
    pub const MICROPHONE: u32 = 4;
    pub const HEADSET: u32 = 5;
    pub const HANDSET: u32 = 6;
    pub const UNKNOWN_DIGITAL_PASSTHROUGH: u32 = 7;
    pub const SPDIF: u32 = 8;
    pub const DIGITAL_AUDIO_DISPLAY_DEVICE: u32 = 9;
}

/// `builtin | usb | bluetooth | virtual | aggregate | other`, from the enumerator that created
/// the endpoint's device (`PKEY_Device_EnumeratorName`: `USB`, `BTHENUM`, `HDAUDIO`…) and its
/// form factor.
pub fn transport(enumerator: Option<&str>, ff: Option<u32>) -> &'static str {
    let e = enumerator.unwrap_or("").to_ascii_uppercase();
    if e.starts_with("BTH") || e == "BLUETOOTH" {
        return "bluetooth";
    }
    if e == "USB" {
        return "usb";
    }
    if ff == Some(form_factor::REMOTE_NETWORK_DEVICE) || ["SWD", "ROOT", "MMDEVAPI", "SW", "VIRTUAL"].contains(&e.as_str()) {
        return "virtual";
    }
    if ff == Some(form_factor::DIGITAL_AUDIO_DISPLAY_DEVICE) || ff == Some(form_factor::SPDIF) {
        return "other";
    }
    if ["HDAUDIO", "INTELAUDIO", "ACPI", "PCI", "SOUNDWIRE", "SDW"].contains(&e.as_str()) {
        return "builtin";
    }
    "other"
}

/// Headphones or headset (`Some(true)`), loudspeakers (`Some(false)`), or not known (`None`,
/// treated as loudspeakers). A Bluetooth output without a known form factor is assumed to be
/// headphones, as on Linux.
pub fn is_headphones(ff: Option<u32>, transport: &str) -> Option<bool> {
    match ff {
        Some(form_factor::HEADPHONES | form_factor::HEADSET | form_factor::HANDSET) => Some(true),
        Some(
            form_factor::SPEAKERS
            | form_factor::LINE_LEVEL
            | form_factor::SPDIF
            | form_factor::DIGITAL_AUDIO_DISPLAY_DEVICE
            | form_factor::REMOTE_NETWORK_DEVICE,
        ) => Some(false),
        _ if transport == "bluetooth" => Some(true),
        _ => None,
    }
}

/// The microphone a session opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputChoice {
    /// The chosen microphone, or the call's, by endpoint id.
    Device(String),
    /// The system's default microphone, following its changes. `missing` is the chosen one
    /// when it is not plugged in (`device_missing`).
    Default { missing: Option<String> },
}

/// Which microphone a session listens to: the one chosen in Khairan, else the call's, else the default one.
#[derive(Debug, Default)]
pub struct MicChoice {
    /// The one chosen in Khairan.
    wanted: Option<String>,
    /// The call's, when it is not the default one.
    call: Option<String>,
    /// The call's ones that could not be opened (an app may keep its own to itself), left alone until the devices change.
    refused: Vec<String>,
}

impl MicChoice {
    pub fn new(wanted: Option<String>) -> MicChoice {
        MicChoice { wanted, ..Default::default() }
    }

    /// Another choice in Khairan (`None`: no longer any).
    pub fn choose(&mut self, wanted: Option<String>) {
        self.wanted = wanted;
    }

    /// The microphone to open now.
    pub fn to_open(&mut self, inputs: &[AudioDevice]) -> InputChoice {
        let choice = choose_input(self.wanted.as_deref(), self.call.as_deref(), inputs);
        if matches!(choice, InputChoice::Default { .. }) {
            self.call = None;
        }
        choice
    }

    /// The call apps record these microphones. True when the one listened to is to be left for another: [`MicChoice::to_open`].
    pub fn follow(&mut self, recorded: &[&str], inputs: &[AudioDevice]) -> bool {
        let left: Vec<&str> = recorded.iter().copied().filter(|id| !self.refused.iter().any(|r| r == id)).collect();
        // Nothing that the call records can be opened: the default one. An empty list would be taken for a call that records nothing.
        let call = if left.is_empty() && !recorded.is_empty() { None } else { call_input(&left, self.call.as_deref(), inputs) };
        let changed = call != self.call;
        self.call = call;
        changed && self.wanted.is_none()
    }

    /// The microphone could not be opened. True when another one is to be opened at once: the default one, for the call's.
    pub fn failed(&mut self) -> bool {
        if self.wanted.is_some() || self.call.is_none() {
            return false;
        }
        self.refused.extend(self.call.take());
        true
    }

    /// A device was plugged in, taken away or changed.
    pub fn devices_changed(&mut self) {
        self.refused.clear();
    }

    /// The one chosen in Khairan is plugged in (`false` without a choice).
    pub fn chosen_is_present(&self, inputs: &[AudioDevice]) -> bool {
        self.wanted.as_ref().is_some_and(|id| inputs.iter().any(|d| &d.id == id))
    }
}

/// `wanted` (`None`: no choice) against the microphones present. `call`: the call's ([`call_input`]), without a choice.
fn choose_input(wanted: Option<&str>, call: Option<&str>, inputs: &[AudioDevice]) -> InputChoice {
    let present = |id: &&str| inputs.iter().any(|d| d.id == *id);
    match wanted {
        Some(id) if present(&id) => InputChoice::Device(id.into()),
        Some(id) => InputChoice::Default { missing: Some(id.into()) },
        None => call.filter(present).map_or(InputChoice::Default { missing: None }, |id| InputChoice::Device(id.into())),
    }
}

/// The call's microphone, by endpoint id, when it is not the default one.
/// `recorded`: what the call apps record. `now`: the answer so far, kept while one of them records that microphone, or none
/// records any (the call is over, or muted).
fn call_input(recorded: &[&str], now: Option<&str>, inputs: &[AudioDevice]) -> Option<String> {
    let default = inputs.iter().find(|d| d.default).map(|d| d.id.as_str());
    let kept = now.map(String::from);
    if recorded.iter().any(|id| Some(*id) == now.or(default)) {
        return kept;
    }
    match recorded.iter().find(|id| inputs.iter().any(|d| d.id == **id)) {
        Some(id) => Some(*id).filter(|id| Some(*id) != default).map(String::from),
        None => kept,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use form_factor as ff;

    #[test]
    fn transports() {
        assert_eq!(transport(Some("BTHENUM"), Some(ff::HEADSET)), "bluetooth");
        assert_eq!(transport(Some("BTHHFENUM"), None), "bluetooth");
        assert_eq!(transport(Some("USB"), Some(ff::HEADSET)), "usb");
        assert_eq!(transport(Some("HDAUDIO"), Some(ff::SPEAKERS)), "builtin");
        assert_eq!(transport(Some("INTELAUDIO"), Some(ff::MICROPHONE)), "builtin");
        // HDMI or DisplayPort audio of the graphics card is on the HD Audio bus too.
        assert_eq!(transport(Some("HDAUDIO"), Some(ff::DIGITAL_AUDIO_DISPLAY_DEVICE)), "other");
        assert_eq!(transport(Some("SWD"), Some(ff::SPEAKERS)), "virtual");
        assert_eq!(transport(Some("ROOT"), None), "virtual");
        assert_eq!(transport(None, Some(ff::REMOTE_NETWORK_DEVICE)), "virtual");
        assert_eq!(transport(None, None), "other");
        assert_eq!(transport(Some("usb"), None), "usb", "case is ignored");
    }

    #[test]
    fn headsets() {
        assert_eq!(is_headphones(Some(ff::HEADPHONES), "usb"), Some(true));
        assert_eq!(is_headphones(Some(ff::HEADSET), "bluetooth"), Some(true));
        assert_eq!(is_headphones(Some(ff::SPEAKERS), "builtin"), Some(false));
        // A Bluetooth speaker says so; a Bluetooth output that says nothing is taken for headphones.
        assert_eq!(is_headphones(Some(ff::SPEAKERS), "bluetooth"), Some(false));
        assert_eq!(is_headphones(None, "bluetooth"), Some(true));
        assert_eq!(is_headphones(Some(10), "builtin"), None);
        assert_eq!(is_headphones(None, "other"), None);
    }

    /// The laptop's microphone, which is the default one, a headset and a webcam.
    fn microphones() -> [AudioDevice; 3] {
        let mic = |id: &str, default| AudioDevice { id: id.into(), name: id.into(), default, transport: "usb".into() };
        [mic("laptop", true), mic("headset", false), mic("webcam", false)]
    }

    #[test]
    fn microphone_choice() {
        let inputs = microphones();
        let default = InputChoice::Default { missing: None };
        assert_eq!(choose_input(None, None, &inputs), default);
        assert_eq!(choose_input(Some("headset"), None, &inputs), InputChoice::Device("headset".into()));
        let missing = InputChoice::Default { missing: Some("table".into()) };
        assert_eq!(choose_input(Some("table"), None, &inputs), missing);
        assert_eq!(choose_input(Some("table"), None, &[]), missing);
        // Without a choice, the call's microphone, while it is there. A choice always wins.
        assert_eq!(choose_input(None, Some("headset"), &inputs), InputChoice::Device("headset".into()));
        assert_eq!(choose_input(None, Some("table"), &inputs), default);
        assert_eq!(choose_input(Some("webcam"), Some("headset"), &inputs), InputChoice::Device("webcam".into()));
        assert_eq!(choose_input(Some("table"), Some("headset"), &inputs), missing, "the interface says that the default one replaces it");
    }

    #[test]
    fn the_microphone_of_the_call_is_followed_when_it_is_not_the_one_listened_to() {
        let inputs = microphones();
        // The call records the default microphone: nothing to follow.
        assert_eq!(call_input(&["laptop"], None, &inputs), None);
        // A headset chosen in the call app alone, then the webcam, then the default one again.
        assert_eq!(call_input(&["headset"], None, &inputs).as_deref(), Some("headset"));
        assert_eq!(call_input(&["webcam"], Some("headset"), &inputs).as_deref(), Some("webcam"));
        assert_eq!(call_input(&["laptop"], Some("headset"), &inputs), None);
    }

    #[test]
    fn a_microphone_that_the_call_still_records_is_not_left() {
        let inputs = microphones();
        // Two apps in a call, or one that shows the level of another microphone.
        assert_eq!(call_input(&["headset", "laptop"], None, &inputs), None);
        assert_eq!(call_input(&["laptop", "headset"], Some("headset"), &inputs).as_deref(), Some("headset"));
        // The call is over, or its microphone is closed while muted: the listening goes on with the same one.
        assert_eq!(call_input(&[], Some("headset"), &inputs).as_deref(), Some("headset"));
        assert_eq!(call_input(&[], None, &inputs), None);
    }

    #[test]
    fn a_microphone_that_windows_does_not_list_is_not_followed() {
        let inputs = microphones();
        // Just plugged in, or hidden from the list: looked at again at the next scan.
        assert_eq!(call_input(&["table"], None, &inputs), None);
        assert_eq!(call_input(&["table"], Some("headset"), &inputs).as_deref(), Some("headset"));
        assert_eq!(call_input(&["table", "webcam"], None, &inputs).as_deref(), Some("webcam"));
        assert_eq!(call_input(&["headset"], None, &[]), None);
    }

    #[test]
    fn a_session_follows_the_call_from_one_microphone_to_the_next() {
        let inputs = microphones();
        let default = InputChoice::Default { missing: None };
        let mut mic = MicChoice::new(None);
        // The listening starts during a call whose headset was chosen in the call app alone.
        assert!(mic.follow(&["headset"], &inputs));
        assert_eq!(mic.to_open(&inputs), InputChoice::Device("headset".into()));
        assert!(!mic.follow(&["headset"], &inputs), "it is listened to already");
        // The headset is unplugged: the default microphone at once, which the call takes too a moment later.
        let unplugged = &inputs[..1];
        assert_eq!(mic.to_open(unplugged), default);
        assert!(!mic.follow(&["laptop"], unplugged), "it is listened to already");
        // Plugged in again, the call goes back to it.
        assert!(mic.follow(&["headset"], &inputs));
        assert_eq!(mic.to_open(&inputs), InputChoice::Device("headset".into()));
        // The end of the call changes nothing.
        assert!(!mic.follow(&[], &inputs));
        assert_eq!(mic.to_open(&inputs), InputChoice::Device("headset".into()));
    }

    #[test]
    fn a_chosen_microphone_is_never_left_for_the_call_s() {
        let inputs = microphones();
        let mut mic = MicChoice::new(Some("webcam".into()));
        assert!(!mic.follow(&["headset"], &inputs));
        assert_eq!(mic.to_open(&inputs), InputChoice::Device("webcam".into()));
        assert!(mic.chosen_is_present(&inputs));
        // Unplugged: the default one, as the interface says.
        assert_eq!(mic.to_open(&inputs[..2]), InputChoice::Default { missing: Some("webcam".into()) });
        assert!(!mic.follow(&["headset"], &inputs[..2]));
        assert!(!mic.chosen_is_present(&inputs[..2]));
        // No choice any more, during the call: the call's at once.
        mic.choose(None);
        assert_eq!(mic.to_open(&inputs), InputChoice::Device("headset".into()));
        assert!(!mic.chosen_is_present(&inputs));
    }

    #[test]
    fn a_microphone_that_the_call_app_keeps_to_itself_leaves_the_default_one() {
        let inputs = microphones();
        let default = InputChoice::Default { missing: None };
        let mut mic = MicChoice::new(None);
        assert!(mic.follow(&["headset"], &inputs));
        assert_eq!(mic.to_open(&inputs), InputChoice::Device("headset".into()));
        assert!(mic.failed(), "another one is to be opened at once");
        assert_eq!(mic.to_open(&inputs), default);
        assert!(!mic.follow(&["headset"], &inputs), "not tried again at each scan");
        // The default one cannot be opened either: tried again later, as a chosen one is.
        assert!(!mic.failed());
        let mut chosen = MicChoice::new(Some("webcam".into()));
        assert!(!chosen.follow(&["headset"], &inputs));
        assert!(!chosen.failed());
        assert_eq!(chosen.to_open(&inputs), InputChoice::Device("webcam".into()));
        // A device was plugged in or taken away: worth another try.
        mic.devices_changed();
        assert!(mic.follow(&["headset"], &inputs));
    }

    #[test]
    fn two_microphones_that_cannot_be_opened_are_both_left_alone() {
        let inputs = microphones();
        // Two call apps, each keeping its microphone to itself.
        let call = ["headset", "webcam"];
        let mut mic = MicChoice::new(None);
        assert!(mic.follow(&call, &inputs));
        assert!(mic.failed());
        assert!(mic.follow(&call, &inputs), "the other one is worth a try");
        assert_eq!(mic.to_open(&inputs), InputChoice::Device("webcam".into()));
        assert!(mic.failed());
        // The default microphone is not closed and opened again at each scan.
        assert!(!mic.follow(&call, &inputs));
        assert_eq!(mic.to_open(&inputs), InputChoice::Default { missing: None });
        mic.devices_changed();
        assert!(mic.follow(&call, &inputs));
    }

    #[test]
    fn a_call_back_to_a_microphone_that_cannot_be_opened_is_heard_by_the_default_one() {
        let inputs = microphones();
        let mut mic = MicChoice::new(None);
        assert!(mic.follow(&["webcam"], &inputs));
        assert!(mic.failed());
        // The headset is worn, then left for the webcam again: it is no longer the one that hears the user.
        assert!(mic.follow(&["webcam", "headset"], &inputs));
        assert_eq!(mic.to_open(&inputs), InputChoice::Device("headset".into()));
        assert!(!mic.follow(&["webcam", "headset"], &inputs), "the call still records it");
        assert!(mic.follow(&["webcam"], &inputs));
        assert_eq!(mic.to_open(&inputs), InputChoice::Default { missing: None });
        assert!(!mic.follow(&["webcam"], &inputs), "it is listened to already");
    }
}
