use super::{RefUpdate, RefUpdateKind};
use crate::{RemoteError, RemoteResult, RemoteUrl};
use gitgrs_git::RemoteName;
use gix::{
    bstr::{BStr, BString, ByteSlice},
    remote::{
        Direction,
        fetch::{
            RefMap,
            refmap::{Mapping, SpecIndex},
        },
    },
};
use std::fs;

/// Record what was fetched in the file `FETCH_HEAD`, for the programs that read
/// it. The upstream of the current branch comes first, and is the one line that
/// is not marked as `not-for-merge`.
pub(super) fn write(
    repository: &gix::Repository,
    remote: &RemoteName,
    url: &RemoteUrl,
    ref_map: &RefMap,
    updates: &[RefUpdate],
) -> RemoteResult<()> {
    let upstream = upstream_on(repository, remote);
    let new_tags = updates
        .iter()
        .filter(|update| update.kind == RefUpdateKind::New)
        .map(|update| update.name.as_bstr())
        .collect::<Vec<_>>();
    let mut for_merge = BString::default();
    let mut others = BString::default();
    for mapping in &ref_map.mappings {
        let (Some(name), Some(id)) = (mapping.remote.as_name(), mapping.remote.as_id()) else {
            continue;
        };
        if !is_recorded(mapping, &new_tags) {
            continue;
        }
        let is_upstream = upstream.as_ref().is_some_and(|upstream| upstream == name);
        let (lines, mark) = if is_upstream {
            (&mut for_merge, "")
        } else {
            (&mut others, "not-for-merge")
        };
        lines.extend_from_slice(format!("{id}\t{mark}\t").as_bytes());
        lines.extend_from_slice(&description(name));
        lines.extend_from_slice(format!("{}\n", shown(url)).as_bytes());
    }
    for_merge.extend_from_slice(&others);
    let path = repository.git_dir().join("FETCH_HEAD");
    fs::write(&path, for_merge).map_err(|source| RemoteError::File { path, source })
}

/// A tag that came along is recorded only when it is new.
fn is_recorded(mapping: &Mapping, new_tags: &[&BStr]) -> bool {
    match mapping.spec_index {
        SpecIndex::ExplicitInRemote(_) => true,
        SpecIndex::Implicit(_) => mapping
            .local
            .as_ref()
            .is_some_and(|name| new_tags.contains(&name.as_bstr())),
    }
}

/// The ref of `remote` that the current branch follows.
fn upstream_on(repository: &gix::Repository, remote: &RemoteName) -> Option<BString> {
    let branch = repository.head_name().ok().flatten()?;
    let of_this_remote = repository
        .branch_remote_name(branch.shorten(), Direction::Fetch)
        .is_some_and(|name| name.as_bstr() == remote.as_bstr());
    of_this_remote
        .then(|| repository.branch_remote_ref_name(branch.as_ref(), Direction::Fetch))
        .flatten()?
        .ok()
        .map(|name| name.as_bstr().to_owned())
}

fn description(name: &BStr) -> BString {
    let quoted = [
        ("refs/heads/", "branch "),
        ("refs/tags/", "tag "),
        ("refs/remotes/", "remote-tracking branch "),
    ]
    .into_iter()
    .find_map(|(prefix, kind)| Some((kind, name.strip_prefix(prefix.as_bytes())?)));
    let (kind, short) = match quoted {
        Some((kind, short)) => (kind, short.as_bstr()),
        None if name == "HEAD" => return BString::default(),
        None => ("", name),
    };
    let mut text = BString::from(kind);
    text.push(b'\'');
    text.extend_from_slice(short);
    text.extend_from_slice(b"' of ");
    text
}

/// The URL as git abbreviates it there.
fn shown(url: &RemoteUrl) -> String {
    let url = url.anonymous().to_string();
    let url = url.trim_end_matches('/');
    url.strip_suffix(".git").unwrap_or(url).to_owned()
}
