use crate::{
    ChangeError, ChangeResult,
    config::{Section, forget_remote, lock_local, replace_remote},
    reflog,
    refs::{delete, edit, target},
    rename::{references_below, rename_refs},
};
use bstr::{BStr, BString, ByteSlice};
use gitgrs_git::{RefName, RemoteName, Repository};
use gix::config::File;
use std::collections::BTreeMap;

/// Add a remote that fetches every branch. The caller fetches from it with a
/// repository that is opened afterwards.
pub fn add_remote(repository: &Repository, remote: &RemoteName, url: &BStr) -> ChangeResult<()> {
    let local = repository.local();
    let url = check_url(url)?;
    let mut config = lock_local(&local)?;
    refuse_taken(&local, &config, remote)?;
    let section = Section::of_remote(remote);
    section.set(&mut config, "url", url)?;
    let refspec = [&b"+refs/heads/*:"[..], &tracking_prefix(remote), b"*"].concat();
    section.set(&mut config, "fetch", refspec.as_bstr())?;
    config.commit()?;
    Ok(())
}

fn check_url(url: &BStr) -> ChangeResult<&BStr> {
    match url.trim() {
        [] => Err(ChangeError::EmptyUrl),
        url => Ok(url.as_bstr()),
    }
}

fn refuse_taken(local: &gix::Repository, config: &File, remote: &RemoteName) -> ChangeResult<()> {
    let snapshot = local.config_snapshot();
    let section = Section::of_remote(remote);
    if section.exists_in(config) || section.exists_in(&snapshot) {
        return Err(ChangeError::RemoteExists(remote.clone()));
    }
    Ok(())
}

fn refuse_missing(config: &File, remote: &RemoteName) -> ChangeResult<()> {
    if Section::of_remote(remote).exists_in(config) {
        Ok(())
    } else {
        Err(ChangeError::NoSuchRemote(remote.clone()))
    }
}

fn tracking_prefix(remote: &RemoteName) -> BString {
    let mut prefix = BString::from("refs/remotes/");
    prefix.extend_from_slice(remote.as_bstr());
    prefix.push(b'/');
    prefix
}

/// Replace the URL that the configuration holds for a remote, before any
/// `url.<base>.insteadOf` applies to it. A URL for pushing alone stays.
///
/// It fails with [`ChangeError::SeveralUrls`] if there is more than one to replace.
pub fn set_remote_url(
    repository: &Repository,
    remote: &RemoteName,
    url: &BStr,
) -> ChangeResult<()> {
    let mut config = lock_local(&repository.local())?;
    replace_url(&mut config, remote, url)?;
    config.commit()?;
    Ok(())
}

fn replace_url(config: &mut File, remote: &RemoteName, url: &BStr) -> ChangeResult<()> {
    let url = check_url(url)?;
    refuse_missing(config, remote)?;
    let section = Section::of_remote(remote);
    if section.count(config, "url") > 1 {
        return Err(ChangeError::SeveralUrls(remote.clone()));
    }
    section.set(config, "url", url)
}

/// Rename a remote along with its branches as they are known here, and with every
/// setting that names it. A URL replaces its own one as [`set_remote_url`] does, and
/// if that fails, the remote keeps its name.
pub fn rename_remote(
    repository: &Repository,
    from: &RemoteName,
    to: &RemoteName,
    url: Option<&BStr>,
) -> ChangeResult<()> {
    let local = repository.local();
    let mut config = lock_local(&local)?;
    refuse_missing(&config, from)?;
    refuse_taken(&local, &config, to)?;
    if let Some(url) = url {
        replace_url(&mut config, from, url)?;
    }
    Section::of_remote(from).rename(&mut config, to.as_bstr())?;
    redirect_fetches(&mut config, from, to)?;
    replace_remote(&mut config, from, to)?;
    rename_refs(
        &local,
        &renamed_refs(&local, from, to)?,
        &reflog::author(repository)?,
        "remote",
    )?;
    config.commit()?;
    Ok(())
}

/// The new names of the branches of a remote as they are known here.
fn renamed_refs(
    local: &gix::Repository,
    from: &RemoteName,
    to: &RemoteName,
) -> ChangeResult<BTreeMap<RefName, RefName>> {
    let (old, new) = (tracking_prefix(from), tracking_prefix(to));
    let mut names = BTreeMap::new();
    for name in tracking_refs(local, from)? {
        let Some(branch) = name.as_bstr().strip_prefix(old.as_slice()) else {
            continue;
        };
        let renamed = RefName::new([new.as_slice(), branch].concat())?;
        names.insert(name, renamed);
    }
    Ok(names)
}

/// Let the fetch refspecs of the remote that is now `to` write to its new branches.
fn redirect_fetches(config: &mut File, from: &RemoteName, to: &RemoteName) -> ChangeResult<()> {
    let separator = b":";
    let old = [separator.as_slice(), &tracking_prefix(from)].concat();
    let new = [separator.as_slice(), &tracking_prefix(to)].concat();
    let name = Some(to.as_bstr());
    let Ok(mut fetches) = config.raw_values_mut_by("remote", name, "fetch") else {
        // It fetches nothing by itself.
        return Ok(());
    };
    for (position, refspec) in fetches.get()?.into_iter().enumerate() {
        fetches.set_at(position, refspec.replacen(&old, &new, 1).as_bstr())?;
    }
    Ok(())
}

/// Forget a remote, its branches as they are known here, and that other branches
/// followed them.
pub fn remove_remote(repository: &Repository, remote: &RemoteName) -> ChangeResult<()> {
    let local = repository.local();
    let mut config = lock_local(&local)?;
    refuse_missing(&config, remote)?;
    Section::of_remote(remote).delete(&mut config);
    forget_remote(&mut config, remote)?;
    let mut deletions = Vec::new();
    for name in tracking_refs(&local, remote)? {
        if let Some(target) = target(&local, &name)? {
            deletions.push(delete(name, target));
        }
    }
    edit(&local, deletions, &reflog::author(repository)?)?;
    config.commit()?;
    Ok(())
}

/// Delete a branch of a remote as it is known here. Nothing changes on the remote, and a
/// fetch brings the branch again if it is still there.
pub fn forget_remote_branch(repository: &Repository, name: &RefName) -> ChangeResult<()> {
    let local = repository.local();
    let target = target(&local, name)?.ok_or_else(|| ChangeError::RefMoved(name.clone()))?;
    let deletion = delete(name.clone(), target);
    edit(&local, [deletion], &reflog::author(repository)?)
}

/// The branches of a remote as they are known here, without those of another remote
/// whose name continues this one's.
fn tracking_refs(local: &gix::Repository, remote: &RemoteName) -> ChangeResult<Vec<RefName>> {
    let prefix = tracking_prefix(remote);
    let nested: Vec<BString> = local
        .remote_names()
        .into_iter()
        .map(RemoteName::new)
        .filter_map(Result::ok)
        .map(|name| tracking_prefix(&name))
        .filter(|other| *other != prefix)
        .filter(|other| other.starts_with(&prefix))
        .collect();
    let mut names = Vec::new();
    for name in references_below(local, prefix.as_bstr())? {
        let name = name?;
        if !nested.iter().any(|other| name.as_bstr().starts_with(other)) {
            names.push(name);
        }
    }
    Ok(names)
}

#[cfg(test)]
mod tests;
