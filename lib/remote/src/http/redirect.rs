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

/// The base URL that a redirected request implies: a request for `base` and
/// `suffix` that ended at `target` means that the repository is at `target`
/// without `suffix`.
pub(super) fn new_base(url: &str, base: &str, target: &str) -> RemoteResult<String> {
    let suffix = url.strip_prefix(base.trim_end_matches('/')).unwrap_or(url);
    target
        .strip_suffix(suffix)
        .map(str::to_owned)
        .ok_or_else(|| RemoteError::Redirect {
            url: url.to_owned(),
            target: target.to_owned(),
            reason: "it does not lead to a repository",
        })
}

#[cfg(test)]
mod tests;
