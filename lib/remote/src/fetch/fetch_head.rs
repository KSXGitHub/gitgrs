use super::{
    RefUpdate, RefUpdateKind,
    to_merge::{ToMerge, only_source, precedence},
};
use crate::{RemoteError, RemoteResult, RemoteUrl};
use gix::{
    bstr::{BStr, BString, ByteSlice},
    remote::fetch::{
        RefMap,
        refmap::{Mapping, SpecIndex},
    },
};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Write},
    path::Path,
};

/// Record what was fetched in the file `FETCH_HEAD`, for the programs that read
/// it. The refs to merge into the current branch come first, and theirs are the
/// lines that are not marked as `not-for-merge`.
pub(super) fn write(
    repository: &gix::Repository,
    url: &RemoteUrl,
    ref_map: &RefMap,
    to_merge: &ToMerge,
    updates: &[RefUpdate],
) -> RemoteResult<()> {
    let mappings = recorded(ref_map, to_merge, updates);
    let chosen = to_merge.choose(&mappings, ref_map);
    let mut for_merge = BString::default();
    let mut others = BString::default();
    for (index, mapping) in mappings.into_iter().enumerate() {
        let (Some(name), Some(id)) = (mapping.remote.as_name(), mapping.remote.as_id()) else {
            continue;
        };
        let (lines, mark) = if chosen.contains(&index) {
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

/// The refs that the file lists. A tag that came along is one of them only when it is new.
fn recorded<'a>(
    ref_map: &'a RefMap,
    to_merge: &ToMerge,
    updates: &[RefUpdate],
) -> Vec<&'a Mapping> {
    let new_tags = updates
        .iter()
        .filter(|update| update.kind == RefUpdateKind::New)
        .map(|update| update.name.as_bstr())
        .collect::<Vec<_>>();
    let is_new = |name: &BString| new_tags.contains(&name.as_bstr());
    let is_followed = |mapping: &Mapping| {
        let name = mapping.remote.as_name();
        name.is_some_and(|name| to_merge.is_followed(name))
    };
    let mappings = ref_map.mappings.iter();
    mappings
        .filter(|mapping| match mapping.spec_index {
            SpecIndex::ExplicitInRemote(_) => is_meant(mapping, ref_map) || is_followed(mapping),
            SpecIndex::Implicit(_) => mapping.local.as_ref().is_none_or(is_new),
        })
        .collect()
}

/// Whether the refspec means this ref. One with a short name can match several refs, of
/// which it means the first that git finds.
fn is_meant(mapping: &Mapping, ref_map: &RefMap) -> bool {
    let refspec = mapping
        .spec_index
        .get(&ref_map.refspecs, &ref_map.extra_refspecs);
    let Some(source) = refspec.and_then(only_source) else {
        return true;
    };
    let rank = |mapping: &Mapping| precedence(source, mapping.remote.as_name()?);
    rank(mapping) == ref_map.mappings.iter().filter_map(rank).min()
}

impl ToMerge {
    /// Where the refs to merge are in the list.
    fn choose(&self, mappings: &[&Mapping], ref_map: &RefMap) -> BTreeSet<usize> {
        match self {
            Self::Followed(names) => names
                .iter()
                .filter_map(|name| place_of(name.as_bstr(), mappings))
                .collect(),
            Self::First => {
                let refspecs = [&ref_map.refspecs, &ref_map.extra_refspecs];
                let first = refspecs.into_iter().flatten().next();
                let is_one_ref = first.and_then(only_source).is_some();
                is_one_ref.then_some(0).into_iter().collect()
            }
            Self::Nothing => BTreeSet::new(),
        }
    }
}

fn place_of(name: &BStr, mappings: &[&Mapping]) -> Option<usize> {
    mappings.iter().position(|mapping| {
        let found = mapping.remote.as_name();
        found.is_some_and(|found| precedence(name, found).is_some())
    })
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
