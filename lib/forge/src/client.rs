use crate::AskError;
use rustls::crypto::{CryptoProvider, ring};
use serde::de::DeserializeOwned;
use std::{
    sync::{Arc, LazyLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use ureq::{
    Agent, Body,
    http::{HeaderMap, Response},
    tls::{Certificate, RootCerts, TlsConfig},
};

const USER_AGENT: &str = concat!("gitgrs/", env!("CARGO_PKG_VERSION"));
const PATIENCE: Duration = Duration::from_secs(15);
/// The details of a commit are far smaller without its files.
const MOST_BYTES: u64 = 1 << 20;
/// A repository that was renamed is at another URL of the same forge.
const MOST_REDIRECTS: usize = 3;

/// Keeps the connections for the next question.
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

/// What a server said.
pub(crate) struct Reply {
    pub(crate) status: u16,
    body: Vec<u8>,
}

impl Reply {
    pub(crate) fn read<Value: DeserializeOwned>(&self) -> Result<Value, AskError> {
        serde_json::from_slice(&self.body).map_err(|_| AskError::Unintelligible)
    }

    /// Why there is no answer, if the status is none that the question allows for.
    pub(crate) fn refusal(&self) -> AskError {
        match self.status {
            401 | 403 => AskError::SignInRequired,
            status => AskError::Status(status),
        }
    }
}

/// Asks the servers, until the user wants no answer any more.
pub(crate) struct Client<'question> {
    is_cancelled: &'question dyn Fn() -> bool,
}

impl<'question> Client<'question> {
    pub(crate) fn new(is_cancelled: &'question dyn Fn() -> bool) -> Self {
        Self { is_cancelled }
    }

    /// Ask for a path of a server, which may send on to another path of its own.
    pub(crate) fn get(&self, origin: &str, path: impl Into<String>) -> Result<Reply, AskError> {
        let mut path = path.into();
        for _ in 0..=MOST_REDIRECTS {
            self.go_on()?;
            let request = AGENT.get(format!("{origin}{path}"));
            let response = request.header("Accept", "application/json").call()?;
            match response.status().as_u16() {
                301 | 302 | 303 | 307 | 308 => {
                    path = next_path(origin, response.headers()).ok_or(AskError::SentElsewhere)?;
                }
                _ => return read(response),
            }
        }
        Err(AskError::SentElsewhere)
    }

    pub(crate) fn post(&self, origin: &str, path: &str, json: &str) -> Result<Reply, AskError> {
        self.go_on()?;
        let request = AGENT.post(format!("{origin}{path}"));
        let request = request.header("Accept", "application/json");
        read(request.content_type("application/json").send(json)?)
    }

    fn go_on(&self) -> Result<(), AskError> {
        if (self.is_cancelled)() {
            return Err(AskError::Cancelled);
        }
        Ok(())
    }
}

/// Where a server sends on to, if that is on the same server.
fn next_path(origin: &str, headers: &HeaderMap) -> Option<String> {
    let location = headers.get("location")?.to_str().ok()?;
    let path = location.strip_prefix(origin).unwrap_or(location);
    // Two slashes are followed by the name of a host.
    let is_path = path.starts_with('/') && !path.starts_with("//");
    is_path.then(|| path.to_owned())
}

fn read(mut response: Response<Body>) -> Result<Reply, AskError> {
    let status = response.status().as_u16();
    if let Some(limit) = limit(status, response.headers()) {
        return Err(limit);
    }
    let body = response.body_mut().with_config().limit(MOST_BYTES);
    Ok(Reply {
        status,
        body: body.read_to_vec()?,
    })
}

/// What the headers say about the limit of requests, if it is reached.
fn limit(status: u16, headers: &HeaderMap) -> Option<AskError> {
    let number = |name: &str| -> Option<u64> { headers.get(name)?.to_str().ok()?.parse().ok() };
    let is_used_up = number("x-ratelimit-remaining") == Some(0);
    let retry_after = number("retry-after");
    if status != 429 && !(status == 403 && (is_used_up || retry_after.is_some())) {
        return None;
    }
    let reset = number("x-ratelimit-reset").or_else(|| number("ratelimit-reset"));
    let until_reset = || {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        Duration::from_secs(reset?).checked_sub(now)
    };
    let wait = retry_after.map(Duration::from_secs).or_else(until_reset);
    Some(AskError::Limited { wait })
}
