pub(crate) use command::Command;
pub(crate) use plan::is_ancestor;
pub use plan::{PushSource, PushSpec};
pub use status::{PushReport, PushStatus, PushedRef, Rejection};

use crate::{
    HookCall, RemoteError, RemoteResult, Session,
    fetch::{find_remote, url_of},
    hook::{self, HookRunner},
    transport::{ChosenBy, Link, Purpose, check_allowed, connect},
};
use advertisement::Advertisement;
use gitgrs_git::{RemoteName, Repository};
use gix::{bstr::BString, remote::Direction};
use gix_transport::client::{MessageKind, WriteMode, blocking_io::Transport};
use plan::{Plan, Planned};
use std::sync::Arc;

mod advertisement;
mod command;
mod messages;
mod plan;
mod report_status;
mod send;
mod status;
mod tracking;

#[derive(Clone, Default)]
pub struct PushOptions {
    /// Update either all refs or none of them.
    pub atomic: bool,
    /// What runs the hooks. Without it, no hook runs.
    pub hooks: Option<Arc<dyn HookRunner>>,
}

/// Update the refs of `remote` as `specs` say, and the remote-tracking branches
/// that follow them.
///
/// A ref that cannot be updated is not an error: [`PushReport::refs`] says so for
/// each one.
pub fn push(
    repository: &Repository,
    remote: &RemoteName,
    specs: &[PushSpec],
    options: &PushOptions,
    session: &Session,
) -> RemoteResult<PushReport> {
    session.check_cancelled()?;
    let mut local = repository.local();
    local.committer_or_set_generic_fallback()?;
    let configured = find_remote(&local, remote)?;
    let url = url_of(&configured, remote, Direction::Push)?;
    check_allowed(&local, &url, ChosenBy::User)?;
    let purpose = Purpose::Push {
        hooks: options.hooks.clone(),
    };
    let Link {
        mut transport,
        failures,
    } = connect(&local, &url, &purpose, session)?;
    let advertisement = Advertisement::read(&mut *transport, local.object_hash())
        .map_err(|error| failures.prefer(session, error))?;
    let mut plan = Plan::new(&local, specs, &advertisement)?;
    if options.atomic {
        plan.make_atomic();
    }
    let mut messages = BString::default();
    if plan.has_commands() {
        let call = pre_push(&local, remote, &url.to_string(), &plan);
        let outcome = hook::run(options.hooks.as_deref(), &call)?;
        if !outcome.accepted {
            say_goodbye(&mut *transport);
            return Err(RemoteError::HookRefused {
                output: outcome.output.to_string(),
            });
        }
        let request = send::Request {
            repository: &local,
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
    let report = PushReport {
        remote_url: url,
        refs: plan.into_refs(),
        messages,
    };
    tracking::follow(&configured, &report.refs)?;
    Ok(report)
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
