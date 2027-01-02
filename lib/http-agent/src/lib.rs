//! How gitgrs talks to a web server.
//!
//! [`http_agent`] asks a question of gitgrs itself, such as what picture a person has.
//! Fetching and pushing take only the pieces, as git has settings for the rest.

use rustls::crypto::{CryptoProvider, ring};
use std::{sync::Arc, time::Duration};
use ureq::{
    Agent,
    tls::{Certificate, RootCerts, TlsConfig},
};

/// What gitgrs calls itself.
pub const USER_AGENT: &str = concat!("gitgrs/", env!("CARGO_PKG_VERSION"));

/// An agent that gives up after `patience`, and keeps its connections for the next question.
///
/// It goes nowhere by itself: a server that refers to another place answers with that, and a
/// status that says no is an answer as well.
#[must_use]
pub fn http_agent(patience: Duration) -> Agent {
    let tls = TlsConfig::builder()
        .unversioned_rustls_crypto_provider(crypto_provider())
        .root_certs(system_certificates())
        .build();
    let config = Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_global(Some(patience))
        .user_agent(USER_AGENT)
        .tls_config(tls);
    config.build().into()
}

/// What encrypts a connection.
#[must_use]
#[expect(
    deprecated,
    reason = "the provider with post-quantum algorithms is aws-lc, which does not link statically"
)]
pub fn crypto_provider() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

/// The certificates that the system trusts, or else the ones that Mozilla does.
#[must_use]
pub fn system_certificates() -> RootCerts {
    let found = rustls_native_certs::load_native_certs().certs;
    if found.is_empty() {
        return RootCerts::WebPki;
    }
    let found = found.iter().map(AsRef::as_ref).map(Certificate::from_der);
    let found: Vec<_> = found.map(|certificate| certificate.to_owned()).collect();
    found.into()
}
