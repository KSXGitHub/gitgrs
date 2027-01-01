//! What becomes of a push when something around it fails.

use super::{MAIN, Pair, spec, statuses};
use crate::support::{Hooks, open, origin, push, refs, session};
use gitgrs_remote::{HookCall, HookOutcome, HookRunner, PushOptions, PushStatus};
use pretty_assertions::assert_eq;
use std::{
    ffi::OsStr,
    fs,
    io::{self, ErrorKind},
    sync::Arc,
};

const TOPIC: &str = "refs/heads/topic";

/// Hooks that write their names, apart from the one that cannot be started.
struct Unstartable(&'static str);

impl HookRunner for Unstartable {
    fn run(&self, call: &HookCall) -> io::Result<HookOutcome> {
        if call.name == self.0 {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(HookOutcome {
            accepted: true,
            output: format!("{}\n", call.name).into(),
        })
    }
}

fn without(hook: &'static str) -> PushOptions {
    PushOptions {
        hooks: Some(Arc::new(Unstartable(hook))),
        ..PushOptions::default()
    }
}

/// How many packs of the remote are kept from being replaced by a better one.
fn kept_packs(pair: &Pair) -> usize {
    let Ok(files) = fs::read_dir(pair.remote.join("objects/pack")) else {
        return 0;
    };
    files
        .map(|file| file.expect("read the directory"))
        .map(|file| file.path())
        .filter(|path| path.extension() == Some(OsStr::new("keep")))
        .count()
}

#[test]
fn a_hook_that_could_refuse_the_push_has_to_run() {
    for hook in ["pre-push", "pre-receive", "update"] {
        let pair = Pair::new();
        let repository = open(&pair.local);
        let specs = [spec(MAIN, MAIN)];
        let error = push(&repository, &origin(), &specs, &without(hook), &session())
            .expect_err("the hook did not run")
            .to_string();
        let expected = format!("cannot run the {hook} hook: permission denied");
        assert!(error.ends_with(&expected), "{error}");
        assert_eq!(refs(&pair.remote), "", "{hook}");
        assert_eq!(kept_packs(&pair), 0, "{hook}");
    }
}

#[test]
fn a_hook_that_cannot_refuse_any_more_does_not_hide_that_the_push_succeeded() {
    for (hook, messages) in [
        (
            "post-receive",
            "pre-receive\nupdate\nerror: cannot run the post-receive hook: permission denied\n\
             post-update\n",
        ),
        (
            "post-update",
            "pre-receive\nupdate\npost-receive\nerror: cannot run the post-update hook: \
             permission denied\n",
        ),
    ] {
        let pair = Pair::new();
        let report = pair.push_with(&[spec(MAIN, MAIN)], &without(hook));
        assert_eq!(report.messages, messages);
        assert_eq!(statuses(&report), [PushStatus::Updated]);
        assert_eq!(pair.local_tip("origin/main"), pair.local_tip("main"));
        assert_eq!(kept_packs(&pair), 0, "{hook}");
    }
}

#[test]
fn a_hook_may_remove_what_protects_the_new_pack() {
    let pair = Pair::new();
    let script = "rm objects/pack/*.keep && echo removed";
    Hooks::install(&pair.remote.join("hooks"), "post-receive", script);
    let options = PushOptions {
        hooks: Some(Arc::new(Hooks)),
        ..PushOptions::default()
    };
    let report = pair.push_with(&[spec(MAIN, MAIN)], &options);
    assert_eq!(report.messages, "removed\n");
    assert_eq!(statuses(&report), [PushStatus::Updated]);
}

#[test]
fn a_tracking_ref_that_cannot_be_moved_does_not_hide_that_the_push_succeeded() {
    for (script, said) in [("echo one", "one\n"), ("printf one", "one\n"), (":", "")] {
        let pair = Pair::new();
        Hooks::install(&pair.remote.join("hooks"), "post-receive", script);
        pair.local.write(".git/refs/remotes/origin/main.lock", "");
        let options = PushOptions {
            hooks: Some(Arc::new(Hooks)),
            ..PushOptions::default()
        };
        let report = pair.push_with(&[spec(MAIN, MAIN), spec(MAIN, TOPIC)], &options);
        assert_eq!(
            statuses(&report),
            [PushStatus::Updated, PushStatus::Updated],
        );
        let messages = report.messages.to_string();
        let error = format!("{said}error: cannot move refs/remotes/origin/main: ");
        assert!(messages.starts_with(&error), "{messages}");
        assert!(messages.ends_with('\n'), "{messages}");
        assert_eq!(pair.local_tip("origin/topic"), pair.local_tip("main"));
    }
}
