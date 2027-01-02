use super::hooks::{CommitHooks, message_path};
use crate::{
    ChangeError, ChangeResult, HookName, HookOutcome,
    hook::run_hook,
    message::{decode, decode_configured, encode},
    unfinished::{self, MERGE_MSG, SQUASH_MSG},
};
use bstr::ByteSlice;
use derive_more::{Display, Error};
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
    /// Why there is nothing of the template in `text`, although there should be.
    pub template_failure: Option<TemplateFailure>,
}

/// The file that `commit.template` names cannot be read.
#[derive(Clone, Debug, Display, Eq, Error, PartialEq)]
#[display("{path}: {reason}")]
pub struct TemplateFailure {
    path: String,
    reason: String,
}

impl TemplateFailure {
    fn new(path: &impl ToString, reason: &impl ToString) -> Self {
        Self {
            path: path.to_string(),
            reason: reason.to_string(),
        }
    }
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
///
/// `amended` is the commit to amend, if it is not about a new one.
pub fn initial_message(
    repository: &Repository,
    amended: Option<CommitId>,
    cancel: &Cancel,
) -> ChangeResult<InitialMessage> {
    let local = repository.local();
    let Proposal {
        text,
        source,
        template_failure,
    } = match amended {
        Some(commit) => Proposal::new(message_of(&local, commit)?, Source::Commit(commit)),
        None => proposal(&local)?,
    };
    let path = message_path(&local);
    fs::write(&path, encode(&local, text.as_bytes())?.bytes).map_err(ChangeError::file(&path))?;
    // The hook runs without the identity if there is none, which only matters for
    // the commit itself.
    let author = repository.signature(Role::Author)?.unwrap_or_default();
    let hooks = CommitHooks {
        repository,
        local: &local,
        index: local.current_dir().join(local.index_path()),
        author: &author,
        cancel,
    };
    let mut call = hooks.call(HookName::PrepareCommitMsg, Some(path.clone()));
    call.arguments.extend(source.arguments());
    let hook = run_hook(repository, call, cancel)?;
    let prepared = match hook {
        HookOutcome::Passed { .. } => {
            let bytes = fs::read(&path).map_err(ChangeError::file(&path))?;
            decode_configured(&local, bytes.as_bstr())
        }
        HookOutcome::Absent | HookOutcome::Failed(_) => text.clone(),
    };
    let committed = if amended.is_some() { text.as_str() } else { "" };
    let text = without_comments(&local, &prepared, committed);
    Ok(InitialMessage {
        text,
        hook,
        template_failure,
    })
}

pub(crate) fn message_of(local: &gix::Repository, commit: CommitId) -> ChangeResult<String> {
    let commit = local.find_commit(commit.object_id())?;
    let commit = commit.decode()?;
    Ok(decode(commit.message, commit.encoding))
}

/// The message before a hook has seen it.
struct Proposal {
    text: String,
    source: Source,
    template_failure: Option<TemplateFailure>,
}

impl Proposal {
    fn new(text: String, source: Source) -> Self {
        Self {
            text,
            source,
            template_failure: None,
        }
    }
}

fn proposal(local: &gix::Repository) -> ChangeResult<Proposal> {
    let squash = unfinished::read(local, SQUASH_MSG)?;
    if let Some(merge) = unfinished::read(local, MERGE_MSG)? {
        let mut text = merge;
        text.extend_from_slice(&squash.unwrap_or_default());
        let text = decode_configured(local, text.as_bstr());
        return Ok(Proposal::new(text, Source::Merge));
    }
    if let Some(squash) = squash {
        let text = decode_configured(local, squash.as_bstr());
        return Ok(Proposal::new(text, Source::Squash));
    }
    let nothing = Proposal::new(String::new(), Source::Nowhere);
    Ok(match template(local) {
        Ok(Some(text)) => Proposal::new(text, Source::Template),
        Ok(None) => nothing,
        Err(failure) => Proposal {
            template_failure: Some(failure),
            ..nothing
        },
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

/// What is in the file that `commit.template` names.
fn template(local: &gix::Repository) -> Result<Option<String>, TemplateFailure> {
    const KEY: &str = "commit.template";
    let config = local.config_snapshot();
    let path = config.trusted_path(KEY).map_err(|error| {
        let value = config.string(KEY).unwrap_or_default();
        TemplateFailure::new(&value, &error)
    })?;
    let Some(path) = path else {
        return Ok(None);
    };
    let path = local.workdir().unwrap_or(local.git_dir()).join(path);
    let content = fs::read(&path).map_err(|error| TemplateFailure::new(&path.display(), &error))?;
    Ok(Some(content.to_str_lossy().into_owned()))
}
