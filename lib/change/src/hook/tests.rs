use super::{HookCall, HookFailure, HookName, HookOutcome, run_hook};
use crate::{
    ChangeError,
    testing::{new_fixture, open},
};
use gitgrs_git::Repository;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
};

fn run(repository: &Repository, call: HookCall) -> HookOutcome {
    run_hook(repository, call, &Cancel::default()).unwrap()
}

fn pre_commit() -> HookCall {
    HookCall::new(HookName::PreCommit, [""; 0])
}

fn passed(output: &str) -> HookOutcome {
    HookOutcome::Passed {
        output: output.to_owned(),
    }
}

#[test]
fn a_repository_without_the_hook_runs_nothing() {
    let fixture = new_fixture();
    assert_eq!(run(&open(&fixture), pre_commit()), HookOutcome::Absent);
}

#[test]
fn a_hook_that_is_not_executable_is_skipped() {
    let fixture = new_fixture();
    fixture.hook("pre-commit", "exit 1");
    let path = fixture.join(".git/hooks/pre-commit");
    fs::set_permissions(path, Permissions::from_mode(0o644)).unwrap();
    assert_eq!(run(&open(&fixture), pre_commit()), HookOutcome::Absent);
}

#[test]
fn a_hook_gets_arguments_input_and_variables_at_the_root_of_the_working_directory() {
    let fixture = new_fixture();
    fixture.hook("pre-push", r#"echo "$1|$2|$#|$EXTRA"; cat; pwd -P"#);
    let call = HookCall {
        input: b"refs\n".to_vec(),
        environment: vec![("EXTRA".into(), "more".into())],
        ..HookCall::new(HookName::PrePush, ["origin", "a b"])
    };
    let root = fixture.path().canonicalize().unwrap();
    assert_eq!(
        run(&open(&fixture), call),
        passed(&format!("origin|a b|2|more\nrefs\n{}\n", root.display())),
    );
}

#[test]
fn a_failure_carries_the_output_of_the_hook() {
    let fixture = new_fixture();
    fixture.hook("pre-commit", "echo no >&2; exit 2");
    let HookOutcome::Failed(failure) = run(&open(&fixture), pre_commit()) else {
        panic!("the hook fails");
    };
    let expected = HookFailure {
        hook: HookName::PreCommit,
        output: "no\n".to_owned(),
    };
    assert_eq!(failure, expected);
    assert_eq!(failure.to_string(), "the pre-commit hook failed:\nno");
}

#[test]
fn a_hook_that_asks_on_the_terminal_fails() {
    let fixture = new_fixture();
    fixture.hook("pre-commit", "kill -TTIN 0");
    let HookOutcome::Failed(failure) = run(&open(&fixture), pre_commit()) else {
        panic!("nobody answers");
    };
    assert!(failure.output.contains("terminal"), "{failure:?}");
}

#[test]
fn a_silent_failure_has_a_message_of_its_own() {
    let failure = HookFailure {
        hook: HookName::CommitMsg,
        output: "\n".to_owned(),
    };
    assert_eq!(failure.to_string(), "the commit-msg hook failed");
}

#[test]
fn two_hooks_report_all_that_failed_or_all_that_they_printed() {
    let failed = |hook, output: &str| {
        HookOutcome::Failed(HookFailure {
            hook,
            output: output.to_owned(),
        })
    };
    let first = failed(HookName::PostCommit, "one\n");
    let second = failed(HookName::PostRewrite, "two\n");
    let both = "one\nthe post-rewrite hook failed:\ntwo";
    let both = failed(HookName::PostCommit, both);
    for (one, other, expected) in [
        (&first, &second, &both),
        (&first, &passed("2"), &first),
        (&passed("1"), &second, &second),
        (&HookOutcome::Absent, &second, &second),
        (&first, &HookOutcome::Absent, &first),
        (&passed("1"), &passed("2"), &passed("12")),
        (&passed("1"), &HookOutcome::Absent, &passed("1")),
    ] {
        assert_eq!(one.clone().and(other.clone()), *expected);
    }
}

#[test]
fn a_script_without_an_interpreter_line_runs_in_the_shell() {
    let fixture = new_fixture();
    let path = fixture.join(".git/hooks/pre-commit");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "echo from $(basename $0) \"$1\"; cat\n").unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
    let call = HookCall {
        input: b"input".to_vec(),
        ..HookCall::new(HookName::PreCommit, ["argument"])
    };
    assert_eq!(
        run(&open(&fixture), call),
        passed("from pre-commit argument\ninput"),
    );
}

#[test]
fn a_hook_whose_interpreter_is_missing_is_an_error_that_names_it() {
    let fixture = new_fixture();
    fixture.hook("pre-commit", "");
    let path = fixture.join(".git/hooks/pre-commit");
    fs::write(&path, "#!/nonexistent/shell\n").unwrap();
    let error = run_hook(&open(&fixture), pre_commit(), &Cancel::default()).unwrap_err();
    assert!(
        matches!(&error, ChangeError::File { path: named, .. } if named.ends_with("hooks/pre-commit")),
        "{error}",
    );
}

#[test]
fn a_configured_directory_is_relative_to_the_working_directory() {
    let fixture = new_fixture();
    fixture.hook("pre-commit", "echo unused");
    fixture.git(["config", "core.hooksPath", "tools/hooks"]);
    fixture.write("tools/hooks/pre-commit", "#!/bin/sh\necho configured\n");
    let path = fixture.join("tools/hooks/pre-commit");
    fs::set_permissions(path, Permissions::from_mode(0o755)).unwrap();
    assert_eq!(run(&open(&fixture), pre_commit()), passed("configured\n"));
}

/// A hook of the linked worktree lives in the main repository, and git has to
/// find the worktree also from another directory.
#[test]
fn a_hook_of_a_linked_worktree_finds_that_worktree() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git(["worktree", "add", "--quiet", "-b", "linked", "linked"]);
    fixture.hook("pre-commit", "cd /; git branch --show-current");
    let repository = Repository::open(&fixture.join("linked")).unwrap();
    assert_eq!(run(&repository, pre_commit()), passed("linked\n"));
}

#[test]
fn a_hook_can_be_cancelled() {
    let fixture = new_fixture();
    fixture.hook("pre-commit", "sleep 20");
    let cancel = Cancel::default();
    cancel.cancel();
    let outcome = run_hook(&open(&fixture), pre_commit(), &cancel);
    assert!(matches!(outcome, Err(ChangeError::Cancelled)));
}

#[test]
fn every_hook_is_found_by_the_name_of_its_file() {
    for (hook, name) in [
        (HookName::PreCommit, "pre-commit"),
        (HookName::PreMergeCommit, "pre-merge-commit"),
        (HookName::PrepareCommitMsg, "prepare-commit-msg"),
        (HookName::CommitMsg, "commit-msg"),
        (HookName::PostCommit, "post-commit"),
        (HookName::PostCheckout, "post-checkout"),
        (HookName::PostMerge, "post-merge"),
        (HookName::PostRewrite, "post-rewrite"),
        (HookName::PrePush, "pre-push"),
        (HookName::PreReceive, "pre-receive"),
        (HookName::Update, "update"),
        (HookName::PostReceive, "post-receive"),
        (HookName::PostUpdate, "post-update"),
    ] {
        assert_eq!(hook.to_string(), name);
        assert_eq!(HookName::from_file_name(name), Some(hook));
    }
    for name in ["", "Update", "PreCommit", "pre-commit.sample", "pre-rebase"] {
        assert_eq!(HookName::from_file_name(name), None, "{name}");
    }
}

/// Push to the repository itself with git, and then run the same hooks here.
#[test]
fn a_hook_that_receives_a_push_runs_where_git_runs_it() {
    let fixture = new_fixture();
    fixture.commit("first");
    for name in ["pre-receive", "update", "post-receive", "post-update"] {
        fixture.hook(name, r#"{ pwd -P; cd "$GIT_DIR"; pwd -P; } > place"#);
        fixture.git(["push", "--quiet", ".", &format!("main:refs/heads/{name}")]);
        let expected = fixture.read(".git/place");
        fixture.write(".git/place", "");
        let call = HookCall::new(HookName::from_file_name(name).unwrap(), [""; 0]);
        assert_eq!(run(&open(&fixture), call), passed(""));
        assert_eq!(fixture.read(".git/place"), expected, "{name}");
        fs::remove_file(fixture.join(".git/hooks").join(name)).unwrap();
    }
}
