use crate::{Environment, RemoteError, RemoteResult, RemoteUrl};
use bstr::{BString, ByteSlice};
use gix::{
    config::{Source, file::SectionRef},
    sec::Trust,
    url::Scheme,
};
use rustls::crypto::{CryptoProvider, ring};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use ureq::{
    Proxy,
    config::Config,
    tls::{Certificate, PemItem, RootCerts, TlsConfig, parse_pem},
};

const USER_AGENT: &str = concat!("gitgrs/", env!("CARGO_PKG_VERSION"));

/// What the configuration says about connections to one URL.
pub(super) struct Settings {
    pub config: Config,
    /// The headers of `http.extraHeader`.
    pub extra_headers: Vec<(String, String)>,
    pub follow_redirects: FollowRedirects,
}

/// Which requests may be redirected.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum FollowRedirects {
    Never,
    /// The one that asks for the refs, which is where a server that moved a
    /// repository says so.
    Initial,
}

impl Settings {
    pub(super) fn new(
        repository: &gix::Repository,
        environment: &Environment,
        url: &RemoteUrl,
    ) -> RemoteResult<Self> {
        let values = HttpValues { repository, url };
        let user_agent = environment
            .text("GIT_HTTP_USER_AGENT")
            .map(str::to_owned)
            .or_else(|| values.text("userAgent"))
            .unwrap_or_else(|| USER_AGENT.to_owned());
        let config = Config::builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .user_agent(user_agent)
            .accept("*/*")
            .proxy(proxy(&values, environment)?)
            .tls_config(tls(&values, environment)?)
            .build();
        Ok(Self {
            config,
            extra_headers: extra_headers(&values),
            follow_redirects: match values.text("followRedirects").as_deref() {
                Some("false" | "no" | "off" | "0") => FollowRedirects::Never,
                _ => FollowRedirects::Initial,
            },
        })
    }
}

/// The `http.*` and `http.<url>.*` values that apply to a URL.
struct HttpValues<'a> {
    repository: &'a gix::Repository,
    url: &'a RemoteUrl,
}

impl HttpValues<'_> {
    /// Every value of `key`, the ones for more specific URLs last.
    fn all(&self, key: &str) -> Vec<BString> {
        let config = self.repository.config_snapshot();
        let mut found = config
            .plumbing()
            .sections_by_name("http")
            .into_iter()
            .flatten()
            .filter(|section| section.meta().trust == Trust::Full)
            // The library puts some variables of the process here. `Environment`
            // has them, and `http.proxy` takes precedence over them.
            .filter(|section| section.meta().source != Source::EnvOverride)
            .filter_map(|section| Some((specificity(section, self.url)?, section.values(key))))
            .collect::<Vec<_>>();
        found.sort_by_key(|(specificity, _)| *specificity);
        found.into_iter().flat_map(|(_, values)| values).collect()
    }

    fn text(&self, key: &str) -> Option<String> {
        self.all(key)
            .pop()
            .filter(|value| !value.is_empty())
            .map(|value| value.to_str_lossy().into_owned())
    }

    fn flag(&self, key: &str) -> Option<bool> {
        let value = self.all(key).pop()?;
        gix::config::Boolean::try_from(value.as_bstr())
            .ok()
            .map(|boolean| boolean.0)
    }

    fn path(&self, key: &str) -> RemoteResult<Option<PathBuf>> {
        let value = self.all(key).pop().filter(|value| !value.is_empty());
        let path = value.map(|value| self.repository.interpolate_path(value));
        Ok(path.transpose()?)
    }
}

/// How closely a section matches a URL, or nothing if it is for another URL. The
/// plain `[http]` section matches every URL, and the least closely.
fn specificity(section: SectionRef<'_>, url: &RemoteUrl) -> Option<usize> {
    let Some(pattern) = section.header().subsection_name() else {
        return Some(0);
    };
    let pattern = RemoteUrl::parse(pattern).ok()?;
    let (wanted, actual) = (pattern.inner(), url.inner());
    let same_server = wanted.scheme == actual.scheme
        && wanted.port_or_default() == actual.port_or_default()
        && host_matches(pattern.host(), url.host());
    let same_user = wanted.user().is_none() || wanted.user() == actual.user();
    let directory = wanted.path.trim_end_with(|character| character == '/');
    let below = actual.path.strip_prefix(directory)?;
    let same_path = below.is_empty() || below.starts_with(b"/");
    (same_server && same_user && same_path).then(|| directory.len().saturating_add(1))
}

/// Whether a host matches a pattern in which `*` stands for one label.
fn host_matches(pattern: &str, host: &str) -> bool {
    let mut labels = host.split('.');
    let all_match = pattern.split('.').all(|wanted| {
        labels
            .next()
            .is_some_and(|label| wanted == "*" || wanted.eq_ignore_ascii_case(label))
    });
    all_match && labels.next().is_none()
}

fn extra_headers(values: &HttpValues<'_>) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    for value in values.all("extraHeader") {
        // An empty value drops the ones before it.
        if value.trim().is_empty() {
            headers.clear();
        } else if let Some((name, value)) = value.to_str_lossy().split_once(':') {
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    }
    headers
}

fn proxy(values: &HttpValues<'_>, environment: &Environment) -> RemoteResult<Option<Proxy>> {
    let for_scheme: &[&str] = match values.url.scheme() {
        Scheme::Http => &["http_proxy", "all_proxy", "ALL_PROXY"],
        _ => &["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"],
    };
    let from_environment = || {
        for_scheme
            .iter()
            .find_map(|name| environment.text(name))
            .map(str::to_owned)
    };
    // An empty value in the configuration means no proxy at all.
    let address = match values.all("proxy").pop() {
        Some(address) if address.is_empty() => None,
        Some(address) => Some(address.to_str_lossy().into_owned()),
        None => from_environment(),
    };
    let Some(address) = address else {
        return Ok(None);
    };
    let invalid = |_| RemoteError::InvalidUrl {
        url: RemoteUrl::parse(&address)
            .map(|url| url.to_string())
            .unwrap_or_default(),
        reason: "it is not the address of a proxy".to_owned(),
    };
    let given = Proxy::new(&address).map_err(invalid)?;
    let exceptions = ["no_proxy", "NO_PROXY"]
        .into_iter()
        .find_map(|name| environment.text(name))
        .unwrap_or_default();
    let mut proxy = Proxy::builder(given.protocol())
        .host(given.host())
        .port(given.port())
        .no_proxy(exceptions);
    if let Some(user) = given.username() {
        proxy = proxy.username(user);
    }
    if let Some(password) = given.password() {
        proxy = proxy.password(password);
    }
    proxy.build().map(Some).map_err(invalid)
}

fn tls(values: &HttpValues<'_>, environment: &Environment) -> RemoteResult<TlsConfig> {
    let authorities = match environment.get("GIT_SSL_CAINFO") {
        Some(file) => Some(PathBuf::from(file)),
        None => values.path("sslCAInfo")?,
    };
    let roots = match authorities {
        Some(file) => certificates_in(&file)?,
        None => system_certificates(),
    };
    let verify =
        environment.get("GIT_SSL_NO_VERIFY").is_none() && values.flag("sslVerify").unwrap_or(true);
    Ok(TlsConfig::builder()
        .unversioned_rustls_crypto_provider(crypto_provider())
        .root_certs(roots)
        .disable_verification(!verify)
        .build())
}

#[expect(
    deprecated,
    reason = "the provider with post-quantum algorithms is aws-lc, which does not link statically"
)]
fn crypto_provider() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

fn certificates_in(file: &Path) -> RemoteResult<RootCerts> {
    let content = fs::read(file).map_err(|source| RemoteError::File {
        path: file.to_owned(),
        source,
    })?;
    Ok(parse_pem(&content)
        .filter_map(|item| match item {
            Ok(PemItem::Certificate(certificate)) => Some(certificate),
            _ => None,
        })
        .collect::<Vec<_>>()
        .into())
}

/// The certificates that the system trusts, or else the ones that Mozilla does.
fn system_certificates() -> RootCerts {
    let found = rustls_native_certs::load_native_certs().certs;
    if found.is_empty() {
        return RootCerts::WebPki;
    }
    found
        .iter()
        .map(AsRef::as_ref)
        .map(Certificate::from_der)
        .map(|certificate| certificate.to_owned())
        .collect::<Vec<_>>()
        .into()
}

#[cfg(test)]
mod tests;
