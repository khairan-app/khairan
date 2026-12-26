//! The addresses this computer can be reached at by the user's other devices, and what an address
//! goes through.

use super::short;
use serde::{Deserialize, Deserializer, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

/// What a device is reached through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Via {
    /// A local network, with or without a cable.
    Wifi,
    Tailscale,
}

impl Via {
    /// As the tables and the interface write it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Via::Wifi => "wifi",
            Via::Tailscale => "tailscale",
        }
    }

    /// What a connection to `ip`, or from it, goes through.
    pub(super) fn of(ip: IpAddr) -> Via {
        if is_tailscales(ip.to_canonical()) { Via::Tailscale } else { Via::Wifi }
    }
}

/// What an address is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AddressKind {
    /// An IP address on a local network, with or without a cable.
    Wifi,
    /// An IP address given by Tailscale.
    Tailscale,
    /// The computer's name on the local network (`brindille.local`).
    Name,
}

/// Where a device can be reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Address {
    pub kind: AddressKind,
    pub value: String,
}

/// What an [`Address`] points to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    Ip(IpAddr),
    Name(String),
}

impl Address {
    /// Where to connect. `None` for what is not an address: it was given by another device.
    pub(super) fn target(&self) -> Option<Target> {
        match self.kind {
            AddressKind::Wifi | AddressKind::Tailscale => self.value.parse().ok().map(Target::Ip),
            AddressKind::Name => {
                let label = self.value.strip_suffix(LOCAL)?;
                is_label(label).then(|| Target::Name(self.value.clone()))
            }
        }
    }
}

/// The addresses another device says it has, of a kind this version knows.
pub(super) fn known<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Address>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|a| serde_json::from_value(a).ok()).collect())
}

/// The addresses of this computer another device of the user can reach it at: those of its local
/// networks first, then Tailscale's, then its name. Never those that lead nowhere from another device:
/// loopback, link-local, containers and virtual machines, another VPN, the mobile network of a phone.
pub(crate) fn local_addresses() -> Vec<Address> {
    let mut out = reachable(&interfaces(), cfg!(target_os = "ios"));
    out.extend(local_name().map(|value| Address { kind: AddressKind::Name, value }));
    out
}

/// Whether a connection from `here`, an address of this device, to `there` stays on a local network, where nobody counts what
/// goes. The address of the other device does not say it alone: the VPN of a house leads to its network from anywhere, by mobile
/// data too.
pub(super) fn is_near(here: IpAddr, there: IpAddr) -> bool {
    stays_near(&interfaces(), here, there, cfg!(target_os = "ios"))
}

/// `iphone`: as in [`reachable`].
fn stays_near(interfaces: &[Interface], here: IpAddr, there: IpAddr, iphone: bool) -> bool {
    let (here, there) = (here.to_canonical(), there.to_canonical());
    // What answers there is another program of this device: it may lead anywhere.
    if here.is_loopback() {
        return false;
    }
    let same_network = |prefix: u8| match (here, there) {
        (IpAddr::V4(a), IpAddr::V4(b)) => (a.to_bits() ^ b.to_bits()).leading_zeros() >= u32::from(prefix),
        (IpAddr::V6(a), IpAddr::V6(b)) => (a.to_bits() ^ b.to_bits()).leading_zeros() >= u32::from(prefix),
        _ => false,
    };
    interfaces.iter().any(|i| i.ip == here && !i.tunnel && !is_virtual(&i.name, iphone) && same_network(i.prefix))
}

/// The addresses of the network interfaces of this device.
fn interfaces() -> Vec<Interface> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_else(|e| {
        tracing::warn!("the network addresses of this computer cannot be read: {e}");
        Vec::new()
    });
    interfaces
        .into_iter()
        .map(|i| Interface {
            ip: i.ip(),
            prefix: match &i.addr {
                if_addrs::IfAddr::V4(a) => a.prefixlen,
                if_addrs::IfAddr::V6(a) => a.prefixlen,
            },
            up: i.is_oper_up(),
            tunnel: i.is_p2p(),
            name: i.name,
        })
        .collect()
}

/// One address of a network interface.
#[derive(Debug, Clone)]
struct Interface {
    name: String,
    ip: IpAddr,
    /// Length of the prefix of its network.
    prefix: u8,
    up: bool,
    /// Whether the system says it only links two ends, as the interface of a VPN does.
    tunnel: bool,
}

/// `iphone`: these are the interfaces of an iPhone.
fn reachable(interfaces: &[Interface], iphone: bool) -> Vec<Address> {
    let kind = |i: &Interface| {
        let IpAddr::V4(ip) = i.ip else { return None };
        if is_tailscales(i.ip) {
            // Other VPNs use these addresses too.
            let named = i.name.to_lowercase().starts_with("tailscale");
            let is = named || interfaces.iter().any(|o| o.name == i.name && o.ip.is_ipv6() && is_tailscales(o.ip));
            return is.then_some(AddressKind::Tailscale);
        }
        // Nobody else is in a network of one or two addresses: a tunnel.
        let network = ip.is_private() && !i.tunnel && i.prefix < 31 && !is_virtual(&i.name, iphone);
        network.then_some(AddressKind::Wifi)
    };
    let mut out: Vec<Address> = Vec::new();
    for wanted in [AddressKind::Wifi, AddressKind::Tailscale] {
        for i in interfaces.iter().filter(|i| i.up && kind(i) == Some(wanted)) {
            let address = Address { kind: wanted, value: i.ip.to_string() };
            if !out.contains(&address) {
                out.push(address);
            }
        }
    }
    out
}

/// Whether `ip` is in the ranges Tailscale gives its addresses from.
fn is_tailscales(ip: IpAddr) -> bool {
    const V4: Ipv4Addr = Ipv4Addr::new(100, 64, 0, 0);
    const V6: Ipv6Addr = Ipv6Addr::new(0xfd7a, 0x115c, 0xa1e0, 0, 0, 0, 0, 0);
    match ip {
        IpAddr::V4(ip) => ip.to_bits() >> 22 == V4.to_bits() >> 22,
        IpAddr::V6(ip) => ip.to_bits() >> 80 == V6.to_bits() >> 80,
    }
}

/// How the names of the interfaces of containers, of virtual machines, and of the VPNs that look like a
/// network card, start. Better one too few, tried in vain, than the only address of a computer missing:
/// a bridge (`br0`) or a switch of Hyper-V the user made may hold it.
const VIRTUAL: &[&str] = &[
    // Containers.
    "docker",
    "podman",
    "cni",
    "flannel",
    "lxcbr",
    "lxdbr",
    "incusbr",
    "waydroid",
    // libvirt, VirtualBox, VMware, Parallels, Multipass, Hyper-V.
    "virbr",
    "vboxnet",
    "virtualbox",
    "vmnet",
    "vmware",
    "vnic",
    "mpqemubr",
    "vethernet (default switch)",
    "vethernet (wsl",
    "vethernet (docker",
    "vethernet (nat)",
    // OpenVPN, ZeroTier.
    "tap",
    "zt",
    "feth",
    "zerotier",
];

/// How the interfaces of a phone's mobile network start: iOS, then the makers of the chips of Android phones. Carriers
/// give private addresses too, and nobody reaches a phone there.
const MOBILE: &[&str] = &["pdp_ip", "rmnet", "r_rmnet", "v4-rmnet", "ccmni", "seth_", "sipa_", "clat"];

fn is_virtual(name: &str, iphone: bool) -> bool {
    let name = name.to_lowercase();
    // A network of Docker's: `br-` and the 12 digits of its id.
    let docker = name.strip_prefix("br-").is_some_and(|id| id.len() == 12 && id.bytes().all(|b| b.is_ascii_hexdigit()));
    // macOS numbers from 100 the bridges it makes for virtual machines and for a shared connection. On an iPhone,
    // which runs no virtual machine, such a bridge is where the computer it lends its connection to finds it.
    let macos = !iphone && name.strip_prefix("bridge").and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n >= 100);
    docker || macos || name.contains("vpn") || VIRTUAL.iter().chain(MOBILE).any(|start| name.starts_with(start))
}

/// End of the names of the local network (mDNS).
const LOCAL: &str = ".local";

/// Whether `s` can be the name of a computer, between two dots.
fn is_label(s: &str) -> bool {
    (1..=63).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && !s.starts_with('-') && !s.ends_with('-')
}

/// The name the computer called `host` answers to on the local network.
fn on_local_network(host: &str) -> Option<String> {
    let label = host.trim().split('.').next().filter(|l| is_label(l) && *l != "localhost")?;
    Some(format!("{label}{LOCAL}"))
}

/// This computer's name on the local network, read once. `None` when nothing here would answer to it.
fn local_name() -> Option<String> {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    NAME.get_or_init(|| on_local_network(&host_name()?)).clone()
}

/// What the user calls this computer, as the other devices show it. `None` when the system has no name
/// for it.
pub(crate) fn computer_name() -> Option<String> {
    #[cfg(target_os = "macos")]
    let name = scutil("ComputerName");
    #[cfg(target_os = "linux")]
    let name = std::fs::read_to_string("/etc/machine-info")
        .ok()
        .and_then(|info| pretty_hostname(&info))
        .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok());
    #[cfg(windows)]
    let name = host_name();
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    let name: Option<String> = None;
    name.map(|name| short(&name)).filter(|name| !name.is_empty() && name != "localhost")
}

/// `PRETTY_HOSTNAME` in `/etc/machine-info`: the name with its spaces and its accents.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "only Linux has this file, tested everywhere"))]
fn pretty_hostname(info: &str) -> Option<String> {
    let name = info.lines().find_map(|line| line.trim().strip_prefix("PRETTY_HOSTNAME="))?;
    let name = name.trim_matches(['"', '\'']).trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// A name of this computer, as macOS keeps it.
#[cfg(target_os = "macos")]
fn scutil(which: &str) -> Option<String> {
    let said = crate::paths::command("/usr/sbin/scutil").args(["--get", which]).stdin(std::process::Stdio::null()).output().ok()?;
    String::from_utf8(said.stdout).ok()
}

fn host_name() -> Option<String> {
    #[cfg(target_os = "macos")]
    let host = scutil("LocalHostName");
    // Avahi is what answers to it.
    #[cfg(target_os = "linux")]
    let host = std::path::Path::new("/run/avahi-daemon/socket")
        .exists()
        .then(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok())
        .flatten();
    #[cfg(windows)]
    let host = crate::paths::registry::read_string(true, r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters", "Hostname");
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    let host = None;
    host
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An interface that is up: its name, one of its addresses with the length of its prefix, and
    /// whether it is a tunnel. Every address here is made up.
    fn up(name: &str, address: &str, tunnel: bool) -> Interface {
        let (ip, prefix) = address.split_once('/').unwrap();
        Interface { name: name.into(), ip: ip.parse().unwrap(), prefix: prefix.parse().unwrap(), up: true, tunnel }
    }

    fn found(interfaces: &[Interface]) -> Vec<(AddressKind, String)> {
        reachable(interfaces, false).into_iter().map(|a| (a.kind, a.value)).collect()
    }

    fn wifi(ip: &str) -> (AddressKind, String) {
        (AddressKind::Wifi, ip.into())
    }

    fn tailscale(ip: &str) -> (AddressKind, String) {
        (AddressKind::Tailscale, ip.into())
    }

    #[test]
    fn on_macos_the_networks_are_kept_and_the_vpns_and_virtual_machines_left_out() {
        let mac = [
            up("lo0", "127.0.0.1/8", false),
            up("lo0", "::1/128", false),
            // Tailscale is one tunnel among others: only its IPv6 address names it.
            up("utun6", "100.99.88.77/32", true),
            up("utun6", "fd7a:115c:a1e0::77/128", true),
            up("en0", "fe80::1c2d:3eff:fe4f:5a6b/64", false),
            up("en0", "192.168.10.23/24", false),
            up("en0", "2001:db8:1::23/64", false),
            // A dock with a cable.
            up("en7", "10.20.0.7/16", false),
            // The same network by both.
            up("en8", "192.168.10.23/24", false),
            up("awdl0", "fe80::acde:48ff:fe00:1122/64", false),
            up("bridge0", "169.254.12.34/16", false),
            up("bridge100", "192.168.64.1/24", false),
            up("bridge101", "192.168.105.1/24", false),
            up("vmnet8", "172.16.55.1/24", false),
            up("vnic0", "10.211.55.2/24", false),
            up("feth2071", "10.147.17.5/24", false),
            up("utun4", "10.8.0.6/24", true),
            up("ipsec0", "10.9.0.6/32", true),
            // Another VPN that uses the addresses of Tailscale.
            up("utun5", "100.70.0.1/32", true),
            up("utun5", "fc00::7000:1/128", true),
        ];
        assert_eq!(found(&mac), [wifi("192.168.10.23"), wifi("10.20.0.7"), tailscale("100.99.88.77")]);
    }

    #[test]
    fn on_linux_a_bridge_that_holds_the_network_is_kept() {
        let mut linux = vec![
            up("lo", "127.0.0.1/8", false),
            up("wlp2s0", "192.168.0.42/24", false),
            up("br0", "10.1.2.3/24", false),
            up("br-lan", "10.1.3.3/24", false),
            up("docker0", "172.17.0.1/16", false),
            up("br-4a5b6c7d8e9f", "172.18.0.1/16", false),
            up("virbr0", "192.168.122.1/24", false),
            up("lxdbr0", "10.77.1.1/24", false),
            up("cni-podman0", "10.88.0.1/16", false),
            up("vboxnet0", "192.168.56.1/24", false),
            // IPv6 is off: the name says it.
            up("tailscale0", "100.66.7.8/32", true),
            up("wg0", "10.0.9.2/24", true),
            up("tun0", "10.8.0.10/24", true),
            up("tap0", "10.8.1.10/24", false),
            up("ztabcdefgh", "10.147.17.6/24", false),
            up("kube-ipvs0", "10.96.0.1/32", false),
            // An address of the Internet is not a local network's.
            up("eth1", "203.0.113.9/24", false),
        ];
        linux.push(Interface { up: false, ..up("enp3s0", "192.168.0.41/24", false) });
        assert_eq!(found(&linux), [wifi("192.168.0.42"), wifi("10.1.2.3"), wifi("10.1.3.3"), tailscale("100.66.7.8")]);
    }

    #[test]
    fn on_windows_the_switches_of_wsl_and_hyper_v_are_left_out_but_not_the_users_own() {
        let windows = [
            up("Tailscale", "100.77.1.2/32", false),
            up("Tailscale", "fd7a:115c:a1e0::102/128", false),
            up("Loopback Pseudo-Interface 1", "127.0.0.1/8", false),
            up("Wi-Fi", "192.168.1.50/24", false),
            // The user put the network card behind a switch of Hyper-V.
            up("vEthernet (Bureau)", "10.0.5.6/24", false),
            up("vEthernet (Default Switch)", "172.28.16.1/20", false),
            up("vEthernet (WSL (Hyper-V firewall))", "172.24.0.1/20", false),
            up("VirtualBox Host-Only Network", "192.168.56.1/24", false),
            up("VMware Network Adapter VMnet8", "192.168.44.1/24", false),
            up("ZeroTier One [0123456789abcdef]", "10.147.17.7/24", false),
            up("OpenVPN TAP-Windows6", "10.8.0.14/24", false),
            // A tunnel Windows does not call one: alone in its network.
            up("Bureau distant", "10.2.0.2/32", false),
        ];
        assert_eq!(found(&windows), [wifi("192.168.1.50"), wifi("10.0.5.6"), tailscale("100.77.1.2")]);
    }

    #[test]
    fn a_phone_gives_its_wifi_and_tailscale_and_never_its_mobile_network() {
        let iphone = [
            up("lo0", "127.0.0.1/8", false),
            up("pdp_ip0", "10.45.12.7/32", true),
            up("pdp_ip1", "10.60.1.2/8", false),
            up("en0", "192.168.10.31/24", false),
            up("ipsec1", "10.9.0.6/32", true),
            up("utun3", "100.88.7.6/32", true),
            up("utun3", "fd7a:115c:a1e0::6/128", true),
            // The computer it lends its connection to is in this network.
            up("bridge100", "172.20.10.1/28", false),
        ];
        let given: Vec<String> = reachable(&iphone, true).into_iter().map(|a| a.value).collect();
        assert_eq!(given, ["192.168.10.31", "172.20.10.1", "100.88.7.6"]);

        let android = [
            up("lo", "127.0.0.1/8", false),
            up("rmnet_data0", "10.170.3.4/29", false),
            up("rmnet_ipa0", "10.171.3.4/30", false),
            up("v4-rmnet_data2", "192.0.0.4/32", false),
            up("ccmni1", "10.33.1.9/8", false),
            up("sipa_eth0", "10.34.1.9/24", false),
            up("wlan0", "192.168.1.60/24", false),
            // It lends its connection, by Wi-Fi and by a cable.
            up("ap0", "192.168.187.1/24", false),
            up("rndis0", "192.168.42.129/24", false),
            up("tun0", "100.88.7.7/32", true),
            up("tun0", "fd7a:115c:a1e0::7/128", true),
        ];
        assert_eq!(found(&android), [wifi("192.168.1.60"), wifi("192.168.187.1"), wifi("192.168.42.129"), tailscale("100.88.7.7")]);
    }

    #[test]
    fn a_connection_is_near_when_both_its_ends_are_on_one_local_network() {
        let phone = [
            up("lo", "127.0.0.1/8", false),
            up("rmnet_data0", "10.170.3.4/29", false),
            up("wlan0", "192.168.1.60/24", false),
            up("wlan0", "fe80::60/64", false),
            // It lends its connection.
            up("ap0", "192.168.187.1/24", false),
            // The VPN of the house, then Tailscale.
            up("tun0", "10.8.0.6/24", true),
            up("tun1", "100.88.7.7/32", true),
        ];
        let is_near = |here: &str, there: &str| stays_near(&phone, here.parse().unwrap(), there.parse().unwrap(), false);
        for (here, there) in [
            ("192.168.1.60", "192.168.1.50"),
            ("::ffff:192.168.1.60", "::ffff:192.168.1.50"),
            ("fe80::60", "fe80::50"),
            ("192.168.187.1", "192.168.187.20"),
        ] {
            assert!(is_near(here, there), "{here} to {there}");
        }
        for (here, there) in [
            // By the VPN: to the network of the house, and to a computer that has it too.
            ("10.8.0.6", "192.168.1.50"),
            ("10.8.0.6", "10.8.0.2"),
            ("100.88.7.7", "100.77.1.2"),
            // By the mobile network.
            ("10.170.3.4", "192.168.1.50"),
            ("10.170.3.4", "10.170.3.5"),
            // Another network of the house, maybe.
            ("192.168.1.60", "192.168.2.50"),
            // The phone went elsewhere since.
            ("192.168.1.61", "192.168.1.50"),
            // Another program of this device leads somewhere.
            ("127.0.0.1", "127.0.0.1"),
        ] {
            assert!(!is_near(here, there), "{here} to {there}");
        }
    }

    #[test]
    fn a_name_is_only_taken_when_the_local_network_can_answer_to_it() {
        assert_eq!(on_local_network("Brindille\n").as_deref(), Some("Brindille.local"));
        assert_eq!(on_local_network("hublot.example.org").as_deref(), Some("hublot.local"));
        for none in ["", "localhost", "-a", "a-", "deux mots", "é", &"a".repeat(64)] {
            assert_eq!(on_local_network(none), None, "{none:?}");
        }
    }

    #[test]
    fn what_another_device_gives_as_an_address_is_checked() {
        let target = |kind, value: &str| Address { kind, value: value.into() }.target();
        assert_eq!(target(AddressKind::Wifi, "192.168.1.50"), Some(Target::Ip("192.168.1.50".parse().unwrap())));
        assert_eq!(target(AddressKind::Tailscale, "fd7a:115c:a1e0::102"), Some(Target::Ip("fd7a:115c:a1e0::102".parse().unwrap())));
        assert_eq!(target(AddressKind::Name, "Brindille.local"), Some(Target::Name("Brindille.local".into())));
        // A name to look up anywhere else, or something else altogether.
        for (kind, bad) in [
            (AddressKind::Name, "example.org"),
            (AddressKind::Name, "a.example.local"),
            (AddressKind::Name, ".local"),
            (AddressKind::Name, "192.168.1.50"),
            (AddressKind::Wifi, "Brindille.local"),
            (AddressKind::Wifi, "192.168.1.50:80"),
            (AddressKind::Wifi, ""),
        ] {
            assert_eq!(target(kind, bad), None, "{bad}");
        }
    }

    #[test]
    fn an_address_tells_what_it_goes_through() {
        for ip in ["100.64.0.0", "100.127.255.255", "::ffff:100.99.88.77", "fd7a:115c:a1e0::77"] {
            assert_eq!(Via::of(ip.parse().unwrap()), Via::Tailscale, "{ip}");
        }
        for ip in ["100.63.255.255", "100.128.0.0", "192.168.1.50", "::ffff:192.168.1.50", "fd7a:115c:a1e1::77", "fe80::1"] {
            assert_eq!(Via::of(ip.parse().unwrap()), Via::Wifi, "{ip}");
        }
        assert_eq!(serde_json::to_string(&Via::Wifi).unwrap(), "\"wifi\"");
        let name = Address { kind: AddressKind::Name, value: "Brindille.local".into() };
        assert_eq!(serde_json::to_string(&name).unwrap(), r#"{"kind":"name","value":"Brindille.local"}"#);
    }

    #[test]
    fn this_computer_only_gives_addresses_another_one_can_reach() {
        for a in local_addresses() {
            // The address itself is not printed: it is a real one.
            let fits = match a.target() {
                Some(Target::Ip(IpAddr::V4(ip))) => ip.is_private() || (a.kind == AddressKind::Tailscale && ip.octets()[0] == 100),
                Some(Target::Name(_)) => a.kind == AddressKind::Name,
                _ => false,
            };
            assert!(fits, "an address of kind {:?}", a.kind);
        }
    }
}
