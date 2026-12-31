//! The HTTPS client of what the Linux and Windows sidecars fetch: models on both, calendar addresses on Windows. It trusts and
//! goes through what a company's network asks for.

use std::sync::Arc;

use anyhow::Result;

/// HTTPS only (redirects included), trusting [`trusted`], through `proxy`, else through that of the environment if it gives one.
/// No time limit: each user sets its own.
pub(crate) fn https_agent(proxy: Option<ureq::Proxy>) -> Result<ureq::AgentBuilder> {
    let system = rustls_native_certs::load_native_certs().unwrap_or_else(|e| {
        crate::log::warn(&format!("the authorities that the system trusts could not be read: {e}"));
        vec![]
    });
    #[expect(deprecated, reason = "deprecated for its lack of post-quantum algorithms; it is the one that ureq brings")]
    let ring = rustls::crypto::ring::default_provider();
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(ring))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(trusted(system))
        .with_no_client_auth();
    let agent = ureq::AgentBuilder::new().tls_config(Arc::new(tls)).https_only(true).try_proxy_from_env(true);
    Ok(match proxy {
        Some(proxy) => agent.proxy(proxy),
        None => agent,
    })
}

/// The authorities whose word is taken for who a site is: those of the `system`, among them that of a company's network, and
/// Mozilla's list, built in. Windows adds an authority to its own list once one of its programs has met it: on a new computer,
/// that of GitHub is not there yet, and no model came.
pub(crate) fn trusted(system: Vec<rustls::pki_types::CertificateDer<'static>>) -> rustls::RootCertStore {
    let mut trusted = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    trusted.add_parsable_certificates(system);
    trusted
}

/// The proxy at `place` (`proxy.example:8080`), as `ureq` takes it. None for an IPv6 address: it would cut it at its first
/// colon, and look for a computer named « [2001 ».
pub(crate) fn proxy_at(place: &str) -> Option<ureq::Proxy> {
    if place.starts_with('[') {
        return None;
    }
    ureq::Proxy::new(place).ok()
}
