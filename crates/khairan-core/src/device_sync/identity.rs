//! This device's key and its group, in `sync/identity.json` of the data folder.
//!
//! The file is readable by the user only. Neither in the database, which is copied to `backups/`, nor
//! in the settings, which every window receives. It remembers the computer it was made on: a data
//! folder copied to another one would otherwise be two devices with one key.

use super::stamp::DeviceId;
use crate::inbound::version::check_format_version;
use crate::paths;
use anyhow::{Context, Error, Result, anyhow};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::error::Unspecified;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use zeroize::{Zeroize, Zeroizing};

/// Version of the file written, and the highest one read.
const VERSION: u32 = 1;
/// Digits of a group's id.
const GROUP_DIGITS: usize = 32;

/// The devices of one person, linked together: its id, and the key of its online space.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Group {
    /// 32 lowercase hexadecimal digits.
    #[serde(deserialize_with = "group_id")]
    pub id: String,
    #[serde(with = "text")]
    pub key: [u8; 32],
}

impl Group {
    /// A new group, of this device alone.
    pub(crate) fn new() -> Result<Group> {
        let id = random::<{ GROUP_DIGITS / 2 }>()?;
        Ok(Group { id: hex(&id), key: random()? })
    }
}

fn group_id<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let id = String::deserialize(d)?;
    let digits = id.len() == GROUP_DIGITS && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if digits { Ok(id) } else { Err(D::Error::custom("not the id of a group")) }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

impl fmt::Debug for Group {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Group").field("id", &self.id).finish_non_exhaustive()
    }
}

/// Tells the computer a key was made on, without naming it.
#[derive(Clone, Serialize, Deserialize)]
struct Machine {
    #[serde(with = "text")]
    salt: [u8; 16],
    /// SHA-256 of the salt, then of the system's id of the computer.
    #[serde(with = "text")]
    hash: [u8; 32],
}

impl Machine {
    fn new(id: &str) -> Result<Machine> {
        let salt = random()?;
        Ok(Machine { salt, hash: Self::hash(&salt, id) })
    }

    fn hash(salt: &[u8; 16], id: &str) -> [u8; 32] {
        Sha256::new().chain_update(salt).chain_update(id).finalize().into()
    }

    fn is(&self, id: &str) -> bool {
        self.hash == Self::hash(&self.salt, id)
    }
}

/// The file, as it is written.
#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    /// The key pair, in PKCS #8.
    key: String,
    /// Absent when the system did not say which computer it runs on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    machine: Option<Machine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<Group>,
}

impl Drop for Stored {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

/// This device's key and its group.
#[derive(Clone)]
pub(crate) struct Identity {
    path: PathBuf,
    pkcs8: Zeroizing<Vec<u8>>,
    public: [u8; 32],
    machine: Option<Machine>,
    foreign: bool,
    group: Option<Group>,
}

impl Identity {
    /// The identity kept in the data folder `dir`; `None` when there is none.
    ///
    /// # Errors
    ///
    /// Fails for a file that cannot be read, is damaged or comes from a later version of Khairan. It is
    /// left as it is.
    pub(crate) fn load(dir: &Path) -> Result<Option<Identity>> {
        // The system takes a moment to say which computer this is.
        let machine = file_in(dir).exists().then(machine_id).flatten();
        Self::load_on(dir, machine.as_deref())
    }

    /// A new key for this computer, kept in the data folder `dir` in the place of any other, without a
    /// group.
    pub(crate) fn create(dir: &Path) -> Result<Identity> {
        Self::create_on(dir, machine_id().as_deref())
    }

    /// Forgets the key kept in the data folder `dir`, if any.
    pub(crate) fn remove(dir: &Path) -> Result<()> {
        let path = file_in(dir);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(e).with_context(|| format!("impossible d'effacer {}", path.display()))
            }
            _ => Ok(()),
        }
    }

    /// [`Self::load`] on the computer `machine`.
    fn load_on(dir: &Path, machine: Option<&str>) -> Result<Option<Identity>> {
        let path = file_in(dir);
        let text = match std::fs::read(&path) {
            Ok(text) => Zeroizing::new(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("impossible de lire {}", path.display())),
        };
        let read = || -> Result<Identity> {
            let mut stored: Stored = serde_json::from_slice(&text)?;
            check_format_version(u64::from(stored.version), VERSION)?;
            let pkcs8 = Zeroizing::new(URL_SAFE_NO_PAD.decode(&stored.key).map_err(|_text| damaged())?);
            let public = public_of(&pkcs8)?;
            let foreign = stored.machine.as_ref().zip(machine).is_some_and(|(made_on, here)| !made_on.is(here));
            Ok(Identity { path: path.clone(), pkcs8, public, machine: stored.machine.take(), foreign, group: stored.group.take() })
        };
        read().map(Some).with_context(|| format!("impossible de lire {}", path.display()))
    }

    /// [`Self::create`] on the computer `machine`.
    pub(super) fn create_on(dir: &Path, machine: Option<&str>) -> Result<Identity> {
        let made = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(no_random)?;
        let pkcs8 = Zeroizing::new(made.as_ref().to_vec());
        let public = public_of(&pkcs8)?;
        let machine = machine.map(Machine::new).transpose()?;
        let id = Identity { path: file_in(dir), pkcs8, public, machine, foreign: false, group: None };
        id.save(None)?;
        Ok(id)
    }

    pub(crate) fn id(&self) -> DeviceId {
        DeviceId::of_key(&self.public)
    }

    pub(crate) fn public_key(&self) -> [u8; 32] {
        self.public
    }

    /// The key pair, in PKCS #8.
    pub(super) fn pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }

    pub(crate) fn group(&self) -> Option<&Group> {
        self.group.as_ref()
    }

    /// Joins `group`, or leaves the one this device was in. Saved first: a failure changes nothing.
    pub(crate) fn set_group(&mut self, group: Option<Group>) -> Result<()> {
        self.save(group.as_ref())?;
        self.group = group;
        Ok(())
    }

    /// Whether the data folder was copied from another computer, which keeps this key: this one needs a
    /// new one ([`Identity::create`]). Never when one of the two did not say which computer it is.
    pub(crate) fn is_foreign(&self) -> bool {
        self.foreign
    }

    /// Writes the file aside, then puts it in its place: a crash leaves the former one whole.
    fn save(&self, group: Option<&Group>) -> Result<()> {
        let stored = Stored { version: VERSION, key: encode(&self.pkcs8), machine: self.machine.clone(), group: group.cloned() };
        let text = Zeroizing::new(serde_json::to_vec_pretty(&stored)?);
        let aside = self.path.with_extension("json.tmp");
        let written = self
            .path
            .parent()
            .map_or(Ok(()), paths::create_private_dir)
            .and_then(|()| paths::write_private(&aside, &text))
            .and_then(|()| std::fs::OpenOptions::new().write(true).open(&aside)?.sync_all())
            .and_then(|()| std::fs::rename(&aside, &self.path));
        if written.is_err() {
            let _ = std::fs::remove_file(&aside);
        }
        written.with_context(|| format!("impossible d'écrire {}", self.path.display()))
    }
}

impl fmt::Debug for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Identity").field("id", &format_args!("{}", self.id())).field("group", &self.group).finish_non_exhaustive()
    }
}

fn file_in(dir: &Path) -> PathBuf {
    dir.join("sync").join("identity.json")
}

/// The public key of a key pair in PKCS #8, checked against the private one.
fn public_of(pkcs8: &[u8]) -> Result<[u8; 32]> {
    let pair = Ed25519KeyPair::from_pkcs8(pkcs8).map_err(|_rejected| damaged())?;
    Ok(pair.public_key().as_ref().try_into()?)
}

fn damaged() -> Error {
    anyhow!("la clé est endommagée")
}

/// `ring` never says why it fails: here, the system gave it no random bytes.
pub(super) fn no_random(_: Unspecified) -> Error {
    anyhow!("générateur aléatoire du système indisponible")
}

/// Random bytes from the system.
pub(super) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    SystemRandom::new().fill(&mut bytes).map_err(no_random)?;
    Ok(bytes)
}

/// Bytes as lowercase hexadecimal digits, as the tables hold a public key.
pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Bytes as a text: base64url, without padding.
pub(super) fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The `N` bytes [`encode`] wrote; `None` for anything else.
pub(super) fn decode<const N: usize>(text: &str) -> Option<[u8; N]> {
    let bytes = Zeroizing::new(URL_SAFE_NO_PAD.decode(text).ok()?);
    bytes.as_slice().try_into().ok()
}

/// Bytes written as a text in JSON (`#[serde(with = "text")]`).
pub(super) mod text {
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer, const N: usize>(bytes: &[u8; N], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::encode(bytes))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<[u8; N], D::Error> {
        let text = std::borrow::Cow::<'de, str>::deserialize(d)?;
        super::decode(&text).ok_or_else(|| D::Error::custom("not the bytes expected"))
    }
}

/// What the app says names this phone among all others.
static GIVEN: OnceLock<String> = OnceLock::new();

/// A phone tells its id to no program: the app asks for it. To be called before the sync starts, once.
pub(crate) fn use_machine_id(id: &str) {
    let _ = GIVEN.set(id.to_string());
}

/// The system's own id of this computer: `IOPlatformUUID` on macOS, `/etc/machine-id` on Linux,
/// `MachineGuid` on Windows. `None` when it cannot be read.
///
/// On a phone, what the app gave. Its data folder is in no backup of the system, and Android moves it to no other
/// phone (`data_extraction_rules.xml`). Apple does not say that a move from one iPhone to the next leaves out what is
/// not backed up: the id is then what tells that the copy is not the phone it was made on.
fn machine_id() -> Option<String> {
    #[cfg(target_os = "macos")]
    let id = {
        // It takes a program to know, for what stays the same as long as Khairan runs.
        static HERE: OnceLock<String> = OnceLock::new();
        let ask = || {
            let ioreg = paths::command("/usr/sbin/ioreg")
                .args(["-rd1", "-c", "IOPlatformExpertDevice"])
                .stdin(std::process::Stdio::null())
                .output()
                .ok()?;
            platform_uuid(&String::from_utf8_lossy(&ioreg.stdout))
        };
        HERE.get().cloned().or_else(|| ask().inspect(|id| drop(HERE.set(id.clone()))))
    };
    #[cfg(target_os = "linux")]
    let id = std::fs::read_to_string("/etc/machine-id").ok();
    #[cfg(windows)]
    let id = paths::registry::read_string(true, r"SOFTWARE\Microsoft\Cryptography", "MachineGuid");
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    let id = GIVEN.get().cloned();
    id.map(|id| id.trim().to_string()).filter(|id| !id.is_empty())
}

/// `IOPlatformUUID` in what `ioreg` prints.
#[cfg_attr(not(target_os = "macos"), allow(dead_code, reason = "only macOS has ioreg, tested everywhere"))]
fn platform_uuid(ioreg: &str) -> Option<String> {
    let line = ioreg.lines().find(|l| l.contains("\"IOPlatformUUID\""))?;
    let id = line.split('=').nth(1)?.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!id.is_empty()).then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn text(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("sync/identity.json")).unwrap()
    }

    #[test]
    fn an_identity_is_kept_for_the_user_only_and_read_back() {
        let d = tempfile::tempdir().unwrap();
        assert!(Identity::load_on(d.path(), Some("one")).unwrap().is_none());
        let mut made = Identity::create_on(d.path(), Some("one")).unwrap();
        assert!(made.group().is_none());
        let group = Group::new().unwrap();
        assert!(group.id.len() == 32 && group.id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{}", group.id);
        made.set_group(Some(group.clone())).unwrap();

        let read = Identity::load_on(d.path(), Some("one")).unwrap().unwrap();
        assert_eq!((read.id(), read.public_key(), read.pkcs8()), (made.id(), made.public_key(), made.pkcs8()));
        assert_eq!(read.id(), DeviceId::of_key(&made.public_key()));
        assert_eq!(read.group(), Some(&group));
        assert!(!read.is_foreign());
        // Nothing is left of the file written aside.
        let names: Vec<_> = std::fs::read_dir(d.path().join("sync")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["identity.json"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&d.path().join("sync/identity.json")), 0o600);
            assert_eq!(mode(&d.path().join("sync")), 0o700);
        }

        made.set_group(None).unwrap();
        assert!(Identity::load_on(d.path(), Some("one")).unwrap().unwrap().group().is_none());
        // Made again, it is another device.
        let again = Identity::create_on(d.path(), Some("one")).unwrap();
        assert_ne!(again.id(), made.id());
        assert_eq!(Identity::load_on(d.path(), Some("one")).unwrap().unwrap().id(), again.id());
    }

    #[test]
    fn a_damaged_identity_is_refused_and_left_as_it_is() {
        let d = tempfile::tempdir().unwrap();
        let mut id = Identity::create_on(d.path(), Some("one")).unwrap();
        id.set_group(Some(Group::new().unwrap())).unwrap();
        let good = text(d.path());
        let changed = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            good.replacen(from, to, 1)
        };
        let json: serde_json::Value = serde_json::from_str(&good).unwrap();
        let key = json["key"].as_str().unwrap();
        // The last characters are of the public key, checked against the private one.
        let other_end = if key.ends_with("AAAA") { "BBBB" } else { "AAAA" };
        let bad = [
            String::new(),
            good[..good.len() / 2].to_string(),
            "[]".to_string(),
            changed(key, &format!("{}{other_end}", &key[..key.len() - 4])),
            changed(key, "not base64!"),
            changed(json["group"]["key"].as_str().unwrap(), "AAAA"),
            changed(json["group"]["id"].as_str().unwrap(), "../elsewhere"),
            changed("\"version\": 1", "\"version\": 2"),
        ];
        for text in bad {
            std::fs::write(d.path().join("sync/identity.json"), &text).unwrap();
            let e = Identity::load_on(d.path(), Some("one")).unwrap_err();
            assert!(format!("{e:#}").contains("identity.json"), "{e:#}");
            // Whatever is wrong, the message holds no key.
            assert!(!format!("{e:#}").contains(&key[..key.len() - 4]), "{e:#}");
            assert_eq!(std::fs::read_to_string(d.path().join("sync/identity.json")).unwrap(), text);
        }
    }

    #[test]
    fn a_data_folder_copied_from_another_computer_is_foreign() {
        let d = tempfile::tempdir().unwrap();
        let foreign = |machine: Option<&str>| Identity::load_on(d.path(), machine).unwrap().unwrap().is_foreign();
        assert!(!Identity::create_on(d.path(), Some("one")).unwrap().is_foreign());
        assert!(!foreign(Some("one")));
        assert!(foreign(Some("two")));
        // A computer that does not say which one it is: nothing to conclude.
        assert!(!foreign(None));
        assert!(!text(d.path()).contains("one"), "the computer is not named");
        Identity::create_on(d.path(), None).unwrap();
        assert!(!foreign(Some("two")));
    }

    #[test]
    fn a_change_that_cannot_be_saved_is_not_made() {
        let d = tempfile::tempdir().unwrap();
        let mut id = Identity::create_on(d.path(), None).unwrap();
        std::fs::remove_dir_all(d.path().join("sync")).unwrap();
        std::fs::write(d.path().join("sync"), "a file where the folder was").unwrap();
        id.set_group(Some(Group::new().unwrap())).unwrap_err();
        assert!(id.group().is_none());
    }

    #[test]
    fn no_key_is_printed() {
        let d = tempfile::tempdir().unwrap();
        let mut id = Identity::create_on(d.path(), Some("one")).unwrap();
        id.set_group(Some(Group { id: "ab".repeat(16), key: [7; 32] })).unwrap();
        let printed = format!("{id:?} {:#?}", id.group());
        assert!(printed.contains(&id.id().to_string()) && printed.contains(&"ab".repeat(16)), "{printed}");
        assert!(!printed.contains("7, 7") && !printed.contains(&encode(id.pkcs8())), "{printed}");
        assert!(!printed.contains(&format!("{:?}", id.pkcs8())), "{printed}");
    }

    #[test]
    fn the_computer_is_told_by_what_its_system_says() {
        let ioreg = "+-o Brindille  <class IOPlatformExpertDevice, id 0x100000200, registered, matched>\n    {\n      \
                     \"IOPlatformSerialNumber\" = \"X0X0X0X0X0\"\n      \
                     \"IOPlatformUUID\" = \"01234567-89AB-CDEF-0123-456789ABCDEF\"\n    }\n";
        assert_eq!(platform_uuid(ioreg).as_deref(), Some("01234567-89AB-CDEF-0123-456789ABCDEF"));
        for nothing in ["", "\"IOPlatformUUID\" = \"\"", "\"IOPlatformUUID\" = <data>"] {
            assert_eq!(platform_uuid(nothing), None, "{nothing}");
        }
        // This one says the same twice, or nothing.
        assert_eq!(machine_id(), machine_id());
    }

    #[test]
    fn bytes_are_read_back_from_their_text_at_their_exact_length() {
        assert_eq!(encode(&[0xfb, 0xff, 0x00]), "-_8A");
        assert_eq!(decode::<3>("-_8A"), Some([0xfb, 0xff, 0x00]));
        for bad in ["", "-_8", "-_8AAA", "+/8A", "-_8A=", "-_8\n", "-_8é"] {
            assert_eq!(decode::<3>(bad), None, "{bad:?}");
        }
        assert_ne!(random::<16>().unwrap(), random::<16>().unwrap());
    }
}
