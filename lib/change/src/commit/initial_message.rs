use super::{hook_call, message_path};
use crate::{
    ChangeError, ChangeResult, HookName, HookOutcome,
    head::Head,
    hook::run_hook,
    message::{decode, decode_configured, encode},
    unfinished::{self, MERGE_MSG, SQUASH_MSG},
};
use bstr::ByteSlice;
use gitgrs_git::{CommitId, Repository, Role};
use gitgrs_worker::Cancel;
use std::{collections::HashSet, ffi::OsString, fs};

/// What a commit dialog shows before the user types anything.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InitialMessage {
    /// The comments of a template or a hook are left out, because [`commit`](super::commit)
    /// keeps every line that looks like one.
    pub text: String,
    /// How the `prepare-commit-msg` hook went. If it failed, `text` is what it would be
    /// without the hook.
    pub hook: HookOutcome,
}

/// Where a message comes from, in the words that the hook gets.
enum Source {
    Nowhere,
    Template,
    Merge,
    Squash,
    Commit(CommitId),
}

impl Source {
    fn arguments(&self) -> Vec<OsString> {
        match self {
            Self::Nowhere => Vec::new(),
            Self::Template => vec!["template".into()],
            Self::Merge => vec!["merge".into()],
            Self::Squash => vec!["squash".into()],
            Self::Commit(commit) => vec!["commit".into(), commit.to_string().into()],
        }
    }
}

/// Propose a message as `git commit` does: that of the commit to amend, the one
/// that a merge or a cherry-pick left, or the template. The `prepare-commit-msg` hook
/// can change each of them, and sees the comments as well.
pub fn initial_message(
    repository: &Repository,
    amend: bool,
    cancel: &Cancel,
) -> ChangeResult<InitialMessage> {
    let local = repository.local();
    let (text, source) = if amend {
        let commit = Head::read(&local)?.commit();
        let commit = commit.ok_or(ChangeError::NoCommitYet)?;
        (message_of(&local, commit)?, Source::Commit(commit))
    } else {
        proposal(&local)?
    };
    let path = message_path(&local);
    fs::write(&path, encode(&local, &text)?.bytes).map_err(ChangeError::file(&path))?;
    // The hook runs without the identity if there is none, which only matters for
    // the commit itself.
    let author = repository.signature(Role::Author)?.unwrap_or_default();
    let mut call = hook_call(
        &local,
        HookName::PrepareCommitMsg,
        Some(path.clone()),
        &author,
    );
    call.arguments.extend(source.arguments());
    let hook = run_hook(repository, call, cancel)?;
    let prepared = match hook {
        HookOutcome::Passed { .. } => {
            let bytes = fs::read(&path).map_err(ChangeError::file(&path))?;
            decode_configured(&local, bytes.as_bstr())
        }
        HookOutcome::Absent | HookOutcome::Failed(_) => text.clone(),
    };
    let committed = if amend { text.as_str() } else { "" };
    let text = without_comments(&local, &prepared, committed);
    Ok(InitialMessage { text, hook })
}

pub(crate) fn message_of(local: &gix::Repository, commit: CommitId) -> ChangeResult<String> {
    let commit = local.find_commit(commit.object_id())?;
    let commit = commit.decode()?;
    Ok(decode(commit.message, commit.encoding))
}

fn proposal(local: &gix::Repository) -> ChangeResult<(String, Source)> {
    let squash = unfinished::read(local, SQUASH_MSG)?;
    if let Some(merge) = unfinished::read(local, MERGE_MSG)? {
        let mut text = merge;
        text.extend_from_slice(&squash.unwrap_or_default());
        return Ok((decode_configured(local, text.as_bstr()), Source::Merge));
    }
    if let Some(squash) = squash {
        return Ok((decode_configured(local, squash.as_bstr()), Source::Squash));
    }
    Ok(match template(local)? {
        Some(text) => (text, Source::Template),
        None => (String::new(), Source::Nowhere),
    })
}

/// Leave out the comments of a template, a hook or a merge, and the blank lines around
/// the rest. A line that is in `committed` is no comment.
fn without_comments(local: &gix::Repository, prepared: &str, committed: &str) -> String {
    let mark = comment_mark(local);
    let committed: HashSet<&str> = committed.lines().collect();
    let kept: Vec<&str> = prepared
        .lines()
        .filter(|line| !line.starts_with(&mark) || committed.contains(line))
        .collect();
    let kept = kept.join("\n");
    match kept.trim_matches('\n') {
        "" => String::new(),
        text => format!("{text}\n"),
    }
}

/// What a comment in a message starts with.
fn comment_mark(local: &gix::Repository) -> String {
    let config = local.config_snapshot();
    let configured = ["core.commentString", "core.commentChar"]
        .iter()
        .find_map(|key| config.string(key))
        .filter(|mark| !mark.is_empty())
        .filter(|mark| mark != "auto");
    match configured {
        Some(mark) => mark.to_str_lossy().into_owned(),
        None => "#".to_owned(),
    }
}

/// The file that `commit.template` names, if it can be read.
fn template(local: &gix::Repository) -> ChangeResult<Option<String>> {
    let Some(path) = local.config_snapshot().trusted_path("commit.template")? else {
        return Ok(None);
    };
    let directory = local.workdir().unwrap_or(local.git_dir());
    let content = fs::read(directory.join(path)).ok();
    Ok(content.map(|content| content.to_str_lossy().into_owned()))
}
