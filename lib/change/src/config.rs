//! Changing a configuration file without touching what else the user wrote there.

pub use user::UserConfig;

mod user;

use crate::{ChangeError, ChangeResult};
use bstr::{BStr, ByteSlice};
use gitgrs_git::{BranchName, RemoteName, Repository};
use gix::config::{File, FileTransaction, KeyRef, Source, file::SectionId};
use std::{
    io,
    path::{Path, PathBuf},
};

/// A configuration file that the user can change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigFile {
    /// That of the repository, which its worktrees share.
    Local,
    /// That of the user.
    Global,
}

/// Set a key such as `user.name`, or delete it where nothing is left of `value`
/// without the white space around it.
///
/// A [`Repository`] keeps the configuration that it was opened with, so the change
/// shows in one that is opened afterwards.
pub fn set_config_value(
    repository: &Repository,
    file: ConfigFile,
    key: &str,
    value: &BStr,
) -> ChangeResult<()> {
    set_config_values(repository, file, &[(key, value)])
}

/// Set a key to nothing in the configuration of the repository, where deleting it would bring
/// back a default.
pub fn empty_config_value(repository: &Repository, key: &str) -> ChangeResult<()> {
    let mut config = lock_local(&repository.local())?;
    set(&mut config, parse_key(key)?, BStr::new(""))?;
    config.commit()?;
    Ok(())
}

/// Do what [`set_config_value`] does for several keys. Either all of them change or none.
pub fn set_config_values(
    repository: &Repository,
    file: ConfigFile,
    values: &[(&str, &BStr)],
) -> ChangeResult<()> {
    let local = repository.local();
    let path = match file {
        ConfigFile::Local => local.config_path(Source::Local)?,
        ConfigFile::Global => choose_global(
            local.config_path(Source::User),
            local.config_path(Source::Git),
        )?,
    };
    let mut config = lock(&local, path)?;
    edit(&mut config, values)?;
    config.commit()?;
    Ok(())
}

/// Set some keys, and delete those whose value is blank.
fn edit(config: &mut File, values: &[(&str, &BStr)]) -> ChangeResult<()> {
    let is_blank = |(_, value): &&(&str, &BStr)| value.trim().is_empty();
    let (blank, filled): (Vec<_>, Vec<_>) = values.iter().partition(is_blank);
    for (key, value) in filled {
        set(config, parse_key(key)?, value.trim().as_bstr())?;
    }
    // Last, so that a section that got a new key is not deleted with its old one.
    for (key, _) in blank {
        unset(config, parse_key(key)?)?;
    }
    Ok(())
}

/// The file in the home directory, unless the user has only the other one.
fn choose_global(
    in_home: gix::Result<PathBuf>,
    in_xdg: gix::Result<PathBuf>,
) -> ChangeResult<PathBuf> {
    Ok(match (in_home, in_xdg) {
        (Ok(home), Ok(xdg)) if !home.exists() && xdg.exists() => xdg,
        (Ok(home), _) => home,
        (Err(_), xdg) => xdg?,
    })
}

fn lock(local: &gix::Repository, path: PathBuf) -> ChangeResult<FileTransaction> {
    let transaction = local.config_file_mut(path.clone());
    transaction.map_err(|error| lock_error(error, &path))
}

/// Why a configuration file cannot be changed.
fn lock_error(error: gix::Error, file: &Path) -> ChangeError {
    let is_held = error
        .iter_errors()
        .filter_map(|cause| cause.downcast_ref::<io::Error>())
        .any(|cause| cause.kind() == io::ErrorKind::AlreadyExists);
    if is_held || error.is_conflict() {
        ChangeError::ConfigLocked(file.with_added_extension("lock"))
    } else {
        error.into()
    }
}

pub(crate) fn lock_local(local: &gix::Repository) -> ChangeResult<FileTransaction> {
    lock(local, local.config_path(Source::Local)?)
}

fn parse_key(text: &str) -> ChangeResult<KeyRef<'_>> {
    let is_word = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    KeyRef::parse_unvalidated(text.as_bytes().as_bstr())
        .filter(|key| !key.section_name.is_empty())
        .filter(|key| is_word(key.section_name))
        .filter(|key| {
            key.value_name
                .starts_with(|first: char| first.is_ascii_alphabetic())
        })
        .filter(|key| is_word(key.value_name))
        .filter(|key| {
            let invalid = key
                .subsection_name
                .and_then(|name| name.find_byteset("\n\0"));
            invalid.is_none()
        })
        .ok_or_else(|| ChangeError::InvalidKey(text.to_owned()))
}

fn set(config: &mut File, key: KeyRef<'_>, value: &BStr) -> ChangeResult<()> {
    config.set_raw_value_by(key.section_name, key.subsection_name, key.value_name, value)?;
    Ok(())
}

/// Delete every value of a key, and the sections that held nothing else.
fn unset(config: &mut File, key: KeyRef<'_>) -> ChangeResult<()> {
    for id in section_ids(config, key.section_name, key.subsection_name) {
        unset_in(config, id, key.value_name);
    }
    Ok(())
}

fn unset_in(config: &mut File, id: SectionId, name: &str) {
    let Some(mut section) = config.section_mut_by_id(id) else {
        return;
    };
    let mut is_changed = false;
    while section.remove(name).is_some() {
        is_changed = true;
    }
    let header = section.header().to_bstring().len();
    let is_bare = section
        .to_bstring()
        .get(header..)
        .map(ByteSlice::trim)
        .is_some_and(<[u8]>::is_empty);
    if is_changed && is_bare {
        config.remove_section_by_id(id);
    }
}

fn section_ids(config: &File, name: &str, subsection: Option<&BStr>) -> Vec<SectionId> {
    config
        .sections_and_ids_by_name(name)
        .into_iter()
        .flatten()
        .filter(|(section, _)| section.header().subsection_name() == subsection)
        .map(|(_, id)| id)
        .collect()
}

/// A section that belongs to a branch or a remote.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Section<'name> {
    kind: &'static str,
    name: &'name BStr,
}

impl<'name> Section<'name> {
    pub(crate) fn of_branch(name: &'name BranchName) -> Self {
        Self {
            kind: "branch",
            name: name.as_bstr(),
        }
    }

    pub(crate) fn of_remote(name: &'name RemoteName) -> Self {
        Self {
            kind: "remote",
            name: name.as_bstr(),
        }
    }

    pub(crate) fn exists_in(self, config: &File) -> bool {
        !section_ids(config, self.kind, Some(self.name)).is_empty()
    }

    fn key(self, value_name: &'static str) -> KeyRef<'name> {
        KeyRef {
            section_name: self.kind,
            subsection_name: Some(self.name),
            value_name,
        }
    }

    pub(crate) fn set(
        self,
        config: &mut File,
        key: &'static str,
        value: &BStr,
    ) -> ChangeResult<()> {
        set(config, self.key(key), value)
    }

    /// How many values a key has in all the sections of this name.
    pub(crate) fn count(self, config: &File, key: &'static str) -> usize {
        config
            .raw_values_by(self.kind, Some(self.name), key)
            .map_or(0, |values| values.len())
    }

    pub(crate) fn unset(self, config: &mut File, key: &'static str) -> ChangeResult<()> {
        unset(config, self.key(key))
    }

    pub(crate) fn delete(self, config: &mut File) {
        for id in section_ids(config, self.kind, Some(self.name)) {
            config.remove_section_by_id(id);
        }
    }

    /// Give a section another name. There may be none, and there may be one of the
    /// new name that was left behind, which goes.
    pub(crate) fn rename(self, config: &mut File, name: &'name BStr) -> ChangeResult<()> {
        if !self.exists_in(config) {
            return Ok(());
        }
        Self { name, ..self }.delete(config);
        config.rename_section(self.kind, Some(self.name), self.kind, Some(name.to_owned()))?;
        Ok(())
    }
}

/// The keys that name a remote for a branch.
const BRANCH_REMOTE: [&str; 2] = ["remote", "pushRemote"];
/// The keys that name a remote for the whole repository.
const MAIN_REMOTE: [&str; 2] = ["remote.pushDefault", "gitg.main-remote"];

/// The sections of branches that name a remote, each with the key that does.
fn branches_of(config: &File, remote: &BStr) -> Vec<(SectionId, &'static str)> {
    let sections = config.sections_and_ids_by_name("branch");
    let mut branches = Vec::new();
    for (section, id) in sections.into_iter().flatten() {
        for key in BRANCH_REMOTE {
            if section.value(key).is_some_and(|value| value == remote) {
                branches.push((id, key));
            }
        }
    }
    branches
}

/// Replace values that name a remote which got another name.
pub(crate) fn replace_remote(
    config: &mut File,
    from: &RemoteName,
    to: &RemoteName,
) -> ChangeResult<()> {
    for (id, key) in branches_of(config, from.as_bstr()) {
        if let Some(mut section) = config.section_mut_by_id(id) {
            section.set(key, to.as_bstr())?;
        }
    }
    for text in MAIN_REMOTE {
        if config
            .raw_value(text)
            .is_ok_and(|value| value == from.as_bstr())
        {
            set(config, parse_key(text)?, to.as_bstr())?;
        }
    }
    Ok(())
}

/// Delete values that name a remote which is gone, along with the upstream branches
/// that they belong to.
pub(crate) fn forget_remote(config: &mut File, remote: &RemoteName) -> ChangeResult<()> {
    for (id, key) in branches_of(config, remote.as_bstr()) {
        if key == "remote" {
            unset_in(config, id, "merge");
        }
        unset_in(config, id, key);
    }
    for text in MAIN_REMOTE {
        if config
            .raw_value(text)
            .is_ok_and(|value| value == remote.as_bstr())
        {
            unset(config, parse_key(text)?)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
