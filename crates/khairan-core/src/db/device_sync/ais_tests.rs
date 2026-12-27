//! The AIs of a computer that read what is asked of it, as its user reads their names on the phone.

use super::asks_tests::computer_and_phone;
use super::testing::*;
use crate::device_sync::stamp::DeviceId;
use crate::model::{DeviceSyncAi, DeviceSyncAis};

fn ai(name: &str, company: Option<&str>) -> DeviceSyncAi {
    DeviceSyncAi { name: Some(name.into()), company: company.map(Into::into) }
}

/// Those of the device `of`, as `d` knows them.
fn told(d: &Device, of: DeviceId) -> Option<DeviceSyncAis> {
    d.sync_devices().unwrap().into_iter().find(|row| row.id == of).unwrap().ais()
}

#[test]
fn a_phone_reads_which_ais_the_computer_asks() {
    let (computer, phone) = computer_and_phone();
    assert_eq!(told(&phone, computer.id), None, "it has not said it yet");
    let one = DeviceSyncAis { report: vec![ai("Codex", Some("OpenAI"))], question: vec![ai("OpenCode", None), DeviceSyncAi::default()] };
    assert!(computer.sync_say_ais(&one).unwrap());
    assert!(!computer.sync_say_ais(&one).unwrap(), "said once");
    sync(&computer, &phone);
    assert_eq!(told(&phone, computer.id), Some(one));
    // Only the local one is left: that is said too.
    assert!(computer.sync_say_ais(&DeviceSyncAis::default()).unwrap());
    sync(&computer, &phone);
    assert_eq!(told(&phone, computer.id), Some(DeviceSyncAis::default()));
    assert_eq!((told(&phone, phone.id), told(&computer, phone.id)), (None, None));
}
