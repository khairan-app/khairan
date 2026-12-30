//! The proxy that Windows is set to go through. The network of a company may let nothing out but by its proxy, which Windows
//! has in its settings: written there, told by a script (PAC) or found on the network. A browser asks Windows for it. `curl`,
//! and the libraries that download, only read the environment (`HTTPS_PROXY`), which nobody fills on Windows.

#[cfg(any(windows, test))]
use std::time::Duration;

/// What the user reads when a proxy asks who they are (status 407), in place of the words of what downloads. Khairan does not
/// answer it with their Windows session: any network could then pretend to have a proxy, and ask.
pub const ASKS_WHO: &str = "le proxy de votre réseau demande de s'identifier, ce que Khairan ne sait pas faire";

/// The proxy that leads to `url`, an `https` address, as Windows is set: `proxy.example:8080`. None when Windows goes there
/// directly, when no proxy of its settings answers, or when the environment gives one, which `curl` and `ureq` read by
/// themselves. None on the other systems either, which are left as they are.
///
/// It may take some seconds, when Windows has a script to fetch: not on the main thread.
pub fn for_url(url: &str) -> Option<String> {
    #[cfg(windows)]
    if !in_environment(|name| std::env::var_os(name)) {
        let asked = url.to_owned();
        return first_that_answers(&within(ASKED_FOR, move || of_windows(&asked))?.ok()?);
    }
    let _ = url;
    None
}

/// How long Windows is waited for: it took 21 seconds to give up on a script that nobody serves.
#[cfg(windows)]
const ASKED_FOR: Duration = Duration::from_secs(40);

/// How long a proxy has to take the connection.
#[cfg(any(windows, test))]
const ANSWERS_IN: Duration = Duration::from_secs(3);

/// The proxies that lead to `url`, in the order to try them: none when Windows goes there directly.
#[cfg(windows)]
fn of_windows(url: &str) -> windows::core::Result<Vec<String>> {
    use windows::Foundation::Uri;
    use windows::Networking::Connectivity::NetworkInformation;
    let way = NetworkInformation::GetProxyConfigurationAsync(&Uri::CreateUri(&url.into())?)?.join()?;
    way.ProxyUris()?.into_iter().map(|proxy| Ok(proxy.AbsoluteUri()?.to_string())).collect()
}

/// What `f` gives, if it does so within `limit`: it is no longer waited for afterwards.
#[cfg(any(windows, test))]
fn within<T: Send + 'static>(limit: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("khairan.proxy".into()).spawn(move || tell.send(f())).ok()?;
    told.recv_timeout(limit).ok()
}

/// Whether the environment, read by `var`, gives a proxy for an `https` address.
#[cfg(any(windows, test))]
fn in_environment(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    ["HTTPS_PROXY", "ALL_PROXY"].iter().any(|name| var(name).is_some_and(|given| !given.is_empty()))
}

/// The first of `proxies` that takes a connection.
#[cfg(any(windows, test))]
fn first_that_answers(proxies: &[String]) -> Option<String> {
    proxies.iter().filter_map(|proxy| place(proxy)).find(|place| answers(place))
}

/// Where a proxy listens: `proxy.example:8080` for `http://proxy.example:8080/`. Of another kind than `http` (SOCKS), it is
/// left out.
#[cfg(any(windows, test))]
fn place(proxy: &str) -> Option<String> {
    let host = proxy.strip_prefix("http://")?.split('/').next().filter(|host| !host.is_empty())?;
    // The colons of an IPv6 address are between brackets.
    let has_port = host.rsplit_once(':').is_some_and(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()));
    Some(if has_port { host.to_owned() } else { format!("{host}:80") })
}

/// Something takes the connections there.
#[cfg(any(windows, test))]
fn answers(place: &str) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    place.to_socket_addrs().is_ok_and(|mut found| found.any(|a| TcpStream::connect_timeout(&a, ANSWERS_IN).is_ok()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn the_first_proxy_that_answers_is_taken() {
        let (first, second) = (TcpListener::bind("127.0.0.1:0").unwrap(), TcpListener::bind("127.0.0.1:0").unwrap());
        let places = [&first, &second].map(|listener| listener.local_addr().unwrap().to_string());
        // Windows writes a SOCKS proxy that way: `curl` would take its kind for a computer's name.
        let proxies = [format!("socks:{}", places[1]), format!("http://{}/", places[0]), format!("http://{}/", places[1])];
        assert_eq!(first_that_answers(&proxies).as_ref(), Some(&places[0]));
        drop(first);
        assert_eq!(first_that_answers(&proxies).as_ref(), Some(&places[1]));
        drop(second);
        assert_eq!(first_that_answers(&proxies), None, "then directly, as if Windows had none");
    }

    #[test]
    fn the_place_of_a_proxy_is_read_from_what_windows_answers() {
        for (proxy, there) in [
            ("http://proxy.example:8080/", "proxy.example:8080"),
            ("http://proxy.example/", "proxy.example:80"),
            ("http://[2001:db8::1]:3128/", "[2001:db8::1]:3128"),
            ("http://[2001:db8::1]/", "[2001:db8::1]:80"),
        ] {
            assert_eq!(place(proxy).as_deref(), Some(there));
        }
        for proxy in ["socks:proxy.example:1080", "https://proxy.example/", "http://", "proxy.example:8080", ""] {
            assert_eq!(place(proxy), None, "{proxy}");
        }
    }

    #[test]
    fn a_proxy_given_in_the_environment_comes_first() {
        let set = |given: &'static str| move |name: &str| (name == given).then(|| "http://mine.example:3128".into());
        assert!(in_environment(set("HTTPS_PROXY")) && in_environment(set("ALL_PROXY")));
        assert!(!in_environment(set("HTTP_PROXY")), "every download is https");
        assert!(!in_environment(|name| (name == "HTTPS_PROXY").then(Default::default)), "an empty one gives none");
    }

    #[test]
    fn windows_is_not_waited_for_without_end() {
        assert_eq!(within(Duration::from_secs(20), || 1), Some(1));
        let (end, ended) = std::sync::mpsc::channel::<()>();
        assert_eq!(within(Duration::from_millis(30), move || ended.recv().is_ok()), None);
        drop(end);
    }

    /// Windows itself, on the computer of the tests: it answers, whatever its settings.
    #[cfg(windows)]
    #[test]
    fn windows_answers() {
        of_windows("https://github.com/").unwrap();
        assert!(of_windows("not an address").is_err());
    }

    /// CI sets its Windows machine so before it runs this one: a test does not touch the settings of whoever runs it.
    #[cfg(windows)]
    #[test]
    #[ignore = "Windows must be set to use the proxy 127.0.0.1:3128"]
    fn the_proxy_that_windows_is_set_to_use_is_taken() {
        let proxy = TcpListener::bind("127.0.0.1:3128").unwrap();
        assert_eq!(for_url("https://github.com/").as_deref(), Some("127.0.0.1:3128"));
        drop(proxy);
        assert_eq!(for_url("https://github.com/"), None, "it no longer answers");
    }

    #[cfg(not(windows))]
    #[test]
    fn the_other_systems_are_left_as_they_are() {
        assert_eq!(for_url("https://github.com/"), None);
    }
}
