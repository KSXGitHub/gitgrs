pub(crate) use command::Command;
pub(crate) use plan::is_ancestor;
pub use plan::{PushSource, PushSpec};
pub use status::{PushAttempt, PushReport, PushStatus, PushedRef, Rejection};

use crate::{
    HookCall, RemoteError, RemoteResult, RemoteUrl, Session,
    fetch::find_remote,
    hook::{self, HookRunner},
    transport::{ChosenBy, Link, Purpose, check_allowed, connect},
};
use advertisement::Advertisement;
use gitgrs_git::{RemoteName, Repository};
use gix::{Remote, bstr::BString};
use gix_transport::client::{MessageKind, WriteMode, blocking_io::Transport};
use messages::add_line;
use plan::{Plan, Planned};
use std::sync::Arc;
use urls::urls_of;

mod advertisement;
mod command;
mod messages;
mod plan;
mod report_status;
mod send;
mod status;
mod tracking;
mod urls;

#[derive(Clone, Default)]
pub struct PushOptions {
    /// Update either all refs or none of them. Where the remote is a repository on this
    /// machine, a disk that fails can still stop the push between two of them, and
    /// [`PushReport::refs`] says which ones have moved.
    pub atomic: bool,
    /// What runs the hooks. Without it, no hook runs.
    pub hooks: Option<Arc<dyn HookRunner>>,
}

/// Update the refs of `remote` as `specs` say, and the remote-tracking branches
/// that follow them.
///
/// A remote may have several URLs for pushing. There is one attempt for each of
/// them, and one that fails does not keep the others from being made. A push that
/// is cancelled after the first of them ends with the attempt that was cancelled.
///
/// A ref that cannot be updated is not an error: [`PushReport::refs`] says so for
/// each one.
pub fn push(
    repository: &Repository,
    remote: &RemoteName,
    specs: &[PushSpec],
    options: &PushOptions,
    session: &Session,
) -> RemoteResult<Vec<PushAttempt>> {
    let mut local = repository.local();
    local.committer_or_set_generic_fallback()?;
    let configured = find_remote(&local, remote)?;
    let push = Push {
        remote: &configured,
        name: remote,
        specs,
        options,
        session: &session.for_operation(),
    };
    let mut attempts = Vec::new();
    for remote_url in urls_of(&configured, remote)? {
        let outcome = push.to(&remote_url);
        let is_cancelled = matches!(outcome, Err(RemoteError::Cancelled));
        if is_cancelled && attempts.is_empty() {
            return Err(RemoteError::Cancelled);
        }
        attempts.push(PushAttempt {
            remote_url,
            outcome,
        });
        if is_cancelled {
            break;
        }
    }
    if attempts.is_empty() {
        return Err(RemoteError::UnknownRemote {
            name: remote.clone(),
        });
    }
    Ok(attempts)
}

/// What is the same for all the URLs of a remote.
struct Push<'a> {
    remote: &'a Remote<'a>,
    name: &'a RemoteName,
    specs: &'a [PushSpec],
    options: &'a PushOptions,
    session: &'a Session,
}

impl Push<'_> {
    fn to(&self, url: &RemoteUrl) -> RemoteResult<PushReport> {
        let Self {
            options, session, ..
        } = self;
        session.check_cancelled()?;
        let local = self.remote.repo();
        check_allowed(local, url, ChosenBy::User)?;
        let purpose = Purpose::Push {
            hooks: options.hooks.clone(),
        };
        let Link {
            mut transport,
            failures,
        } = connect(local, url, &purpose, session)?;
        let advertisement = Advertisement::read(&mut *transport, local.object_hash())
            .map_err(|error| failures.prefer(session, error))?;
        let mut plan = Plan::new(local, self.specs, &advertisement)?;
        if options.atomic {
            plan.make_atomic();
        }
        let mut messages = BString::default();
        if plan.has_commands() {
            let call = pre_push(local, self.name, &url.to_string(), &plan);
            let outcome = hook::run(options.hooks.as_deref(), &call);
            // A cancellation can stop the hook, which is no failure of the hook then.
            session.check_cancelled()?;
            let outcome = outcome?;
            if !outcome.accepted {
                say_goodbye(&mut *transport);
                return Err(RemoteError::HookRefused {
                    output: outcome.output.to_string(),
                });
            }
            let request = send::Request {
                repository: local,
                plan: &plan,
                advertisement: &advertisement,
                atomic: options.atomic,
            };
            let response = request.send(&mut *transport, &failures, session)?;
            messages = response.messages;
            plan.settle(&response.report);
        } else {
            say_goodbye(&mut *transport);
        }
        Ok(self.follow(plan.into_refs(), messages))
    }

    /// Move the remote-tracking refs after the pushed ones, and say how it went.
    fn follow(&self, refs: Vec<PushedRef>, mut messages: BString) -> PushReport {
        for left_behind in tracking::follow(self.remote, &refs) {
            add_line(&mut messages, &format!("error: {left_behind}"));
        }
        PushReport { refs, messages }
    }
}

/// Tell a server that waits for commands that there are none. The push is over
/// either way, so a failure does not matter.
fn say_goodbye(transport: &mut dyn Transport) {
    if transport.connection_persists_across_multiple_requests() {
        let _ = transport
            .request(WriteMode::Binary, MessageKind::Flush, false)
            .map(gix_transport::client::blocking_io::RequestWriter::into_read);
    }
}

fn pre_push(repository: &gix::Repository, remote: &RemoteName, url: &str, plan: &Plan) -> HookCall {
    let hash = repository.object_hash();
    let mut input = BString::default();
    for planned in plan.commands() {
        let Planned {
            command, source, ..
        } = planned;
        input.extend_from_slice(source);
        input.extend_from_slice(format!(" {} ", command.new_id(hash)).as_bytes());
        input.extend_from_slice(command.name.as_bstr());
        input.extend_from_slice(format!(" {}\n", command.old_id(hash)).as_bytes());
    }
    HookCall {
        git_dir: repository.git_dir().to_owned(),
        directory: repository
            .workdir()
            .unwrap_or_else(|| repository.git_dir())
            .to_owned(),
        name: "pre-push",
        arguments: vec![remote.as_bstr().to_owned(), url.into()],
        input,
    }
}
