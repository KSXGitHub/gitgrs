use derive_more::{Display, Error, From};
use rustls::crypto::{CryptoProvider, ring};
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};
use ureq::{
    Agent,
    tls::{Certificate, RootCerts, TlsConfig},
};

const USER_AGENT: &str = concat!("gitgrs/", env!("CARGO_PKG_VERSION"));
const PATIENCE: Duration = Duration::from_secs(10);
/// A picture of this size in bytes is not one of a face.
const MOST_BYTES: u64 = 1 << 20;

/// Why the server did not say whether there is a picture.
#[derive(Debug, Display, Error, From)]
#[non_exhaustive]
pub enum FetchError {
    #[display("The server answered with the status {_0}.")]
    #[error(ignore)]
    Status(u16),
    Connection(ureq::Error),
}

/// Keeps the connection for the next picture.
static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let tls = TlsConfig::builder()
        .unversioned_rustls_crypto_provider(crypto_provider())
        .root_certs(certificates())
        .build();
    let config = Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_global(Some(PATIENCE))
        .user_agent(USER_AGENT)
        .tls_config(tls);
    config.build().into()
});

#[expect(
    deprecated,
    reason = "the provider with post-quantum algorithms is aws-lc, which does not link statically"
)]
fn crypto_provider() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

/// The certificates that the system trusts, or else the ones that Mozilla does.
fn certificates() -> RootCerts {
    let found = rustls_native_certs::load_native_certs().certs;
    if found.is_empty() {
        return RootCerts::WebPki;
    }
    let found = found.iter().map(AsRef::as_ref).map(Certificate::from_der);
    let found: Vec<_> = found.map(|certificate| certificate.to_owned()).collect();
    found.into()
}

/// Ask for a file. There is none if the server says so.
pub(crate) fn fetch(url: &str) -> Result<Option<Vec<u8>>, FetchError> {
    let mut response = AGENT.get(url).call()?;
    match response.status().as_u16() {
        200 => {
            let body = response.body_mut().with_config().limit(MOST_BYTES);
            Ok(Some(body.read_to_vec()?))
        }
        404 => Ok(None),
        status => Err(FetchError::Status(status)),
    }
}
