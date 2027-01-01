//! Where a push to a remote goes.

use crate::{RemoteResult, RemoteUrl};
use bstr::{BStr, BString, ByteSlice};
use gitgrs_git::RemoteName;
use gix::{
    Remote,
    config::{File, section::is_trusted},
    remote::Direction,
};

/// The URLs for pushing to a remote. Where it has none for pushing alone, and a
/// `pushInsteadOf` applies to some of its URLs, git pushes to those and leaves out
/// the others.
pub(super) fn urls_of(remote: &Remote<'_>, name: &RemoteName) -> RemoteResult<Vec<RemoteUrl>> {
    let config = remote.repo().config_snapshot();
    let config = config.plumbing();
    if values(config, name, "pushurl").is_empty() {
        let rules = Rule::all(config);
        let rewritten = values(config, name, "url")
            .iter()
            .filter_map(|url| rewrite(url.as_bstr(), &rules))
            .map(RemoteUrl::parse)
            .collect::<RemoteResult<Vec<_>>>()?;
        if !rewritten.is_empty() {
            return Ok(rewritten);
        }
    }
    let urls = remote.urls(Direction::Push).cloned();
    Ok(urls.map(RemoteUrl::from).collect())
}

/// The values of a setting of a remote, which an empty one clears.
fn values(config: &File, name: &RemoteName, key: &str) -> Vec<BString> {
    let values = config.strings_filter_by("remote", name.as_bstr(), key, is_trusted);
    let values = values.unwrap_or_default();
    let latest = values.rsplit(|value| value.is_empty()).next();
    latest.unwrap_or_default().to_vec()
}

/// A `url.<base>.pushInsteadOf`.
struct Rule {
    base: BString,
    prefix: BString,
}

impl Rule {
    fn all(config: &File) -> Vec<Self> {
        let sections = config
            .sections_by_name_and_filter("url", is_trusted)
            .into_iter()
            .flatten();
        sections
            .filter_map(|section| {
                let base = section.header().subsection_name()?.to_owned();
                Some((base, section.values("pushInsteadOf")))
            })
            .flat_map(|(base, prefixes)| {
                let rule = move |prefix| Self {
                    base: base.clone(),
                    prefix,
                };
                prefixes.into_iter().map(rule)
            })
            .collect()
    }

    fn rewrite(&self, url: &BStr) -> Option<BString> {
        let rest = url.strip_prefix(self.prefix.as_slice())?;
        Some([self.base.as_slice(), rest].concat().into())
    }
}

/// What the rule with the longest prefix makes of a URL, and the first one of
/// several such rules.
fn rewrite(url: &BStr, rules: &[Rule]) -> Option<BString> {
    let rewritten = rules
        .iter()
        .rev()
        .filter_map(|rule| Some((rule.prefix.len(), rule.rewrite(url)?)));
    let (_, url) = rewritten.max_by_key(|(length, _)| *length)?;
    Some(url)
}
