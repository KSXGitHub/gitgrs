use super::{RefUpdate, RefUpdateKind};
use crate::{RemoteError, RemoteResult, RemoteUrl};
use gitgrs_git::RemoteName;
use gix::{
    bstr::{BStr, BString, ByteSlice},
    refspec::{Instruction, RefSpec, instruction::Fetch},
    remote::{
        Direction,
        fetch::{
            RefMap,
            refmap::{Mapping, SpecIndex},
        },
    },
};
use std::{
    fs::File,
    io::{self, Write},
    mem,
    path::Path,
};

/// Record what was fetched in the file `FETCH_HEAD`, for the programs that read
/// it. The ref to merge into the current branch comes first, and is the one line
/// that is not marked as `not-for-merge`.
pub(super) fn write(
    repository: &gix::Repository,
    remote: &RemoteName,
    url: &RemoteUrl,
    ref_map: &RefMap,
    updates: &[RefUpdate],
) -> RemoteResult<()> {
    let followed = Followed::by_current_branch(repository);
    let mut merges_next = followed.is_none() && starts_with_one_ref(ref_map);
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
        let is_upstream = followed
            .as_ref()
            .is_some_and(|followed| followed.is(remote, name));
        let (lines, mark) = if is_upstream || mem::take(&mut merges_next) {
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
    write_whole(&path, &for_merge).map_err(|source| RemoteError::File { path, source })
}

/// Write the file, and leave it empty if the disk is full. What reads a part of the
/// record takes it for all of it.
fn write_whole(path: &Path, content: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(content).inspect_err(|_| {
        let _ = file.set_len(0);
    })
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

/// Whether the first refspec is for one ref rather than for a pattern. That ref is
/// the one to merge into a branch that follows nothing.
fn starts_with_one_ref(ref_map: &RefMap) -> bool {
    let is_one_ref = |refspec: &RefSpec| match refspec.to_ref().instruction() {
        Instruction::Fetch(Fetch::Only { src } | Fetch::AndUpdate { src, .. }) => {
            !src.contains(&b'*')
        }
        _ => false,
    };
    ref_map.refspecs.first().is_some_and(is_one_ref)
}

/// The ref of a remote that a branch follows.
struct Followed {
    remote: Option<BString>,
    name: BString,
}

impl Followed {
    fn by_current_branch(repository: &gix::Repository) -> Option<Self> {
        let branch = repository.head_name().ok().flatten()?;
        let name = repository.branch_remote_ref_name(branch.as_ref(), Direction::Fetch)?;
        Some(Self {
            remote: repository
                .branch_remote_name(branch.shorten(), Direction::Fetch)
                .map(|remote| remote.as_bstr().to_owned()),
            name: name.ok()?.as_bstr().to_owned(),
        })
    }

    fn is(&self, remote: &RemoteName, name: &BStr) -> bool {
        self.name == name
            && self
                .remote
                .as_ref()
                .is_some_and(|own| own == remote.as_bstr())
    }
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
