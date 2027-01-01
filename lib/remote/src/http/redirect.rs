use crate::{RemoteError, RemoteResult};
use ureq::http::Uri;

/// Where a redirect from `url` to `location` leads.
///
/// A redirect from HTTPS to HTTP is refused, because whoever can read the
/// connection could then answer in the place of the server.
pub(super) fn target(url: &str, location: &str) -> RemoteResult<String> {
    let refuse = |reason| RemoteError::Redirect {
        url: url.to_owned(),
        target: location.to_owned(),
        reason,
    };
    let base = url
        .parse::<Uri>()
        .map_err(|_| refuse("the address is not a URL"))?;
    let target = absolute(&base, location)
        .as_deref()
        .map(str::parse::<Uri>)
        .and_then(Result::ok)
        .ok_or_else(|| refuse("the target is not a URL"))?;
    match (base.scheme_str(), target.scheme_str()) {
        (Some("https"), Some("http")) => Err(refuse("it leaves the encrypted connection")),
        (_, Some("http" | "https")) => Ok(target.to_string()),
        _ => Err(refuse("only HTTP and HTTPS are followed")),
    }
}

/// The target with what it leaves out because it is the same as in `base`.
fn absolute(base: &Uri, location: &str) -> Option<String> {
    let scheme = base.scheme_str()?;
    let authority = base.authority()?;
    let first_part = location.split(['/', '?', '#']).next()?;
    if first_part.ends_with(':') {
        return Some(location.to_owned());
    }
    if location.starts_with("//") {
        return Some(format!("{scheme}:{location}"));
    }
    if location.starts_with('/') {
        return Some(format!("{scheme}://{authority}{location}"));
    }
    let (directory, _) = base.path().rsplit_once('/')?;
    Some(format!("{scheme}://{authority}{directory}/{location}"))
}

/// What is asked of a repository: the whole URL, which is below its base URL.
#[derive(Clone, Copy, Debug)]
pub(super) struct RequestUrl<'url> {
    pub whole: &'url str,
    pub base: &'url str,
}

impl RequestUrl<'_> {
    /// The base URL of a repository that has moved, given where this request for it
    /// ended: at the new base, followed by what followed the old one.
    pub(super) fn base_after(self, target: &str) -> RemoteResult<String> {
        let Self { whole, base } = self;
        let suffix = whole.strip_prefix(base.trim_end_matches('/'));
        target
            .strip_suffix(suffix.unwrap_or(whole))
            .map(str::to_owned)
            .ok_or_else(|| RemoteError::Redirect {
                url: whole.to_owned(),
                target: target.to_owned(),
                reason: "it does not lead to a repository",
            })
    }
}

#[cfg(test)]
mod tests;
