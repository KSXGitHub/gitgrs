use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

/// What a part of the path of a URL cannot hold as it is.
pub(crate) const ESCAPED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Where a forge has a repository.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Place {
    is_encrypted: bool,
    host: String,
    /// The port, if it is not the usual one.
    port: Option<u16>,
    /// The parts of the path, without the `.git` at the end.
    path: Vec<String>,
}

impl Place {
    /// Nothing if no website can be there.
    #[must_use]
    pub fn new(is_encrypted: bool, host: &str, port: Option<u16>, path: &str) -> Option<Self> {
        let host = host.to_ascii_lowercase();
        // These two take SSH at the port of HTTPS, and have no website.
        let host = match host.as_str() {
            "ssh.github.com" | "www.github.com" => "github.com".to_owned(),
            "altssh.gitlab.com" => "gitlab.com".to_owned(),
            _ => host,
        };
        let is_name = host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'));
        let is_address = host.contains(':')
            && host
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b':' | b'.'));
        if host.is_empty() || !(is_name || is_address) {
            return None;
        }
        let path = path.trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        let path: Vec<_> = path
            .split('/')
            .filter(|part| !part.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let is_plain = |part: &String| part != "." && part != "..";
        if path.is_empty() || !path.iter().all(is_plain) {
            return None;
        }
        let usual = if is_encrypted { 443 } else { 80 };
        Some(Self {
            is_encrypted,
            host: if is_address {
                format!("[{host}]")
            } else {
                host
            },
            port: port.filter(|port| *port != usual),
            path,
        })
    }

    pub(crate) fn host(&self) -> &str {
        &self.host
    }

    /// The host, and the port if it is not the usual one.
    #[must_use]
    pub fn authority(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }

    /// What every URL of the website begins with.
    pub(crate) fn origin(&self) -> String {
        let scheme = if self.is_encrypted { "https" } else { "http" };
        format!("{scheme}://{}", self.authority())
    }

    /// The path as a forge with groups inside of groups writes it.
    pub(crate) fn full_path(&self) -> String {
        self.path.join("/")
    }

    /// The owner and the name as a part of a URL, for a forge that knows only these two.
    pub(crate) fn owner_and_name(&self) -> Option<String> {
        let [owner, name] = self.path.as_slice() else {
            return None;
        };
        let [owner, name] = [owner, name].map(|part| utf8_percent_encode(part, ESCAPED));
        Some(format!("{owner}/{name}"))
    }
}

#[cfg(test)]
mod tests;
