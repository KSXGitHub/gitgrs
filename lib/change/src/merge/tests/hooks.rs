//! The hooks of a merge, here and with git.

use super::{conflicting, diverged, into, other, run};
use crate::{
    ChangeError, CommitRequest, Destination, FastForward, HookName, MergeOutcome, MergeSource,
    Unfinished, abort, commit, initial_message, merge,
    testing::{copy, files, new_fixture, open, paths, ref_name, snapshot, state},
    unfinished,
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, thread, time::Duration};

/// Have the hooks of a merge write down the order in which they run, what is staged, which
/// files are there and which commit is checked out.
fn listen(fixture: &Fixture) {
    for name in [
        "pre-commit",
        "pre-merge-commit",
        "prepare-commit-msg",
        "commit-msg",
        "post-merge",
    ] {
        let staged = "$(git diff --cached --name-only)";
        let head = "$(git log -1 --format=%s)";
        let file = r#"$(test -f "$1" && basename "$1" && cat "$1")"#;
        let script = format!(r#"echo "{name}|{staged}|$(echo *)|{head}|{file}|$2" >> .git/seen"#);
        fixture.hook(name, &script);
    }
}

#[test]
fn the_hooks_of_a_merge_see_the_same_as_with_git() {
    let fixture = diverged();
    listen(&fixture);
    let reference = Fixture::empty_directory();
    copy(&fixture, &reference);
    reference.git(["merge", "--quiet", "--no-ff", "--no-edit", "theirs"]);
    into(&fixture, &Destination::Head).unwrap();
    let seen = |fixture: &Fixture| String::from_utf8(fixture.read(".git/seen")).unwrap();
    assert_eq!(
        seen(&fixture),
        "pre-merge-commit|c|a b c|add b||\n\
         prepare-commit-msg|c|a b c|add b|MERGE_MSG\nMerge branch 'theirs'|merge\n\
         commit-msg|c|a b c|add b|MERGE_MSG\nMerge branch 'theirs'|\n\
         post-merge||a b c|Merge branch 'theirs'||\n",
    );
    assert_eq!(seen(&fixture), seen(&reference));
}

#[test]
fn what_the_hook_stages_stays_for_the_next_commit_as_with_git() {
    let fixture = diverged();
    fixture.hook("pre-merge-commit", "echo 1 > d; git add d");
    let reference = Fixture::empty_directory();
    copy(&fixture, &reference);
    reference.git(["merge", "--quiet", "--no-ff", "--no-edit", "theirs"]);
    into(&fixture, &Destination::Head).unwrap();
    for fixture in [&fixture, &reference] {
        assert_eq!(fixture.git(["status", "--porcelain"]), "A  d");
        let committed = fixture.git(["ls-tree", "--name-only", "HEAD"]);
        assert_eq!(committed, "a\nb\nc");
    }
}

/// Files that `git merge` leaves for the next commit.
const STATE: [&str; 5] = [
    "AUTO_MERGE",
    "MERGE_HEAD",
    "MERGE_MODE",
    "MERGE_MSG",
    "ORIG_HEAD",
];

/// The [`state`] of a repository, and what says that an operation waits.
fn waiting(fixture: &Fixture) -> (String, [Option<String>; 5]) {
    let files = STATE.map(|name| fs::read_to_string(fixture.join(".git").join(name)).ok());
    (state(fixture, fixture.path()), files)
}

/// `theirs` changes `a`, deletes `gone` and adds `new` and `ignored`. `main` is checked out,
/// has a commit of its own, a local change of `b`, and an untracked file. Git ignores what is
/// in the place of `ignored`.
fn busy() -> Fixture {
    let fixture = new_fixture();
    for name in ["a", "gone"] {
        fixture.write(name, "1");
    }
    fixture.write(".gitignore", "ignored\n");
    fixture.git(["add", "--all"]);
    fixture.git(["commit", "--quiet", "--message=first"]);
    fixture.git(["switch", "--quiet", "--create", "theirs"]);
    for name in ["a", "new", "ignored"] {
        fixture.write(name, "2");
    }
    fixture.git(["rm", "--quiet", "gone"]);
    fixture.git(["add", "--force", "a", "new", "ignored"]);
    fixture.git(["commit", "--quiet", "--message=theirs"]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("b", "1", "ours");
    for name in ["b", "ignored", "untracked"] {
        fixture.write(name, "by the user");
    }
    fixture
}

fn twin(fixture: &Fixture) -> Fixture {
    let twin = Fixture::empty_directory();
    copy(fixture, &twin);
    twin
}

/// Merge with git, which the hook keeps from making a commit.
fn refuse_with_git(fixture: &Fixture) {
    let merge = ["merge", "--quiet", "--no-ff", "--no-edit", "theirs"];
    let output = fixture.try_git_in(fixture.path(), merge);
    assert!(!output.status.success());
}

fn assert_uncommitted(
    outcome: Result<MergeOutcome, ChangeError>,
    is_expected: impl FnOnce(&ChangeError) -> bool,
) {
    let Err(ChangeError::Uncommitted { cause, operation }) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(operation, Unfinished::Merge);
    assert!(is_expected(&cause), "{cause:?}");
}

fn is_refusal(hook: HookName) -> impl FnOnce(&ChangeError) -> bool {
    move |cause| matches!(cause, ChangeError::Hook(failure) if failure.hook == hook)
}

/// What a hook can do to the files and the index of a merge.
const MEDDLE: &str = "echo hook > a; echo hook > new; echo hook > gone; echo hook > more; \
                      echo hook > ignored; git add a gone more";

#[test]
fn a_merge_that_a_hook_refuses_waits_as_with_git() {
    for hook in [
        HookName::PreMergeCommit,
        HookName::PrepareCommitMsg,
        HookName::CommitMsg,
    ] {
        for meddling in ["true", MEDDLE, "rm a; mkdir a"] {
            let fixture = busy();
            fixture.hook(&hook.to_string(), &format!("{meddling}; exit 1"));
            let reference = twin(&fixture);
            refuse_with_git(&reference);
            assert_uncommitted(into(&fixture, &Destination::Head), is_refusal(hook));
            assert_eq!(waiting(&fixture), waiting(&reference), "{hook}: {meddling}");
        }
    }
}

/// Git would say that the merge waits, although nothing of it is left.
#[test]
fn a_hook_that_takes_a_merge_back_ends_it() {
    let fixture = busy();
    fixture.hook("pre-merge-commit", "git reset --quiet --hard; exit 1");
    let reference = twin(&fixture);
    refuse_with_git(&reference);
    let outcome = into(&fixture, &Destination::Head);
    assert!(matches!(outcome, Err(ChangeError::Hook(_))), "{outcome:?}");
    assert_eq!(files(fixture.path()), files(reference.path()));
    assert_eq!(unfinished(&open(&fixture)), None);
}

#[test]
fn a_refused_merge_is_given_up_as_with_git() {
    let fixture = busy();
    fixture.hook("commit-msg", "exit 1");
    let reference = twin(&fixture);
    refuse_with_git(&reference);
    reference.git(["merge", "--abort"]);
    into(&fixture, &Destination::Head).unwrap_err();
    abort(&open(&fixture), &Cancel::default()).unwrap();
    assert_eq!(
        snapshot(&fixture, fixture.path()),
        snapshot(&reference, reference.path()),
    );
    assert!(!fixture.join(".git/MERGE_HEAD").exists());
    assert_eq!(fixture.read("b"), b"by the user");
}

#[test]
fn the_next_commit_ends_a_refused_merge_as_with_git() {
    let fixture = busy();
    let script = r#"test -e .git/allowed || { touch .git/allowed; echo more >> "$1"; exit 1; }"#;
    fixture.hook("commit-msg", script);
    let reference = twin(&fixture);
    refuse_with_git(&reference);
    reference.git(["commit", "--quiet", "--no-edit"]);
    into(&fixture, &Destination::Head).unwrap_err();
    let repository = open(&fixture);
    let message = initial_message(&repository, None, &Cancel::default()).unwrap();
    let request = CommitRequest {
        message: message.text,
        ..CommitRequest::default()
    };
    commit(&repository, &request, &Cancel::default()).unwrap();
    let describe = |fixture: &Fixture| fixture.git(["log", "-1", "--format=%T %P %B"]);
    assert_eq!(describe(&fixture), describe(&reference));
    assert_eq!(
        snapshot(&fixture, fixture.path()).replace(&fixture.git(["rev-parse", "HEAD"]), ""),
        snapshot(&reference, reference.path()).replace(&reference.git(["rev-parse", "HEAD"]), ""),
    );
}

/// A program that is ended while a hook runs leaves what the hook sees.
#[test]
fn nothing_is_locked_while_a_hook_runs() {
    let fixture = busy();
    for name in ["pre-merge-commit", "prepare-commit-msg", "commit-msg"] {
        let script = "find .git . -maxdepth 1 -name '*.lock' -o -name '.gitgrs-*' >> .git/seen; \
                      cat .git/MERGE_HEAD >> .git/seen";
        fixture.hook(name, script);
    }
    let theirs = fixture.git(["rev-parse", "theirs"]);
    into(&fixture, &Destination::Head).unwrap();
    let seen = String::from_utf8(fixture.read(".git/seen")).unwrap();
    assert_eq!(seen, format!("{theirs}\n").repeat(3));
    assert!(!fixture.join(".git/MERGE_HEAD").exists());
}

#[test]
fn what_the_user_writes_during_a_hook_stays() {
    for (ending, is_merged) in [("exit 0", true), ("exit 1", false)] {
        let fixture = busy();
        let script = format!("for name in a new; do echo work > $name; done; {ending}");
        fixture.hook("commit-msg", &script);
        assert_eq!(into(&fixture, &Destination::Head).is_ok(), is_merged);
        for name in ["a", "new"] {
            assert_eq!(fixture.read(name), b"work\n", "{name}");
        }
    }
}

#[test]
fn a_merge_that_is_cancelled_during_a_hook_waits() {
    let fixture = busy();
    fixture.hook("pre-merge-commit", "touch .git/started; sleep 20");
    let cancel = Cancel::default();
    let (started, canceller) = (fixture.join(".git/started"), cancel.clone());
    let thread = thread::Builder::new()
        .spawn(move || {
            while !started.exists() {
                thread::sleep(Duration::from_millis(1));
            }
            canceller.cancel();
        })
        .unwrap();
    let source = MergeSource::Ref(ref_name("refs/heads/theirs"));
    let destination = Destination::Head;
    let never = FastForward::Never;
    let outcome = merge(&open(&fixture), &source, &destination, never, &cancel);
    thread.join().unwrap();
    assert_uncommitted(outcome, |cause| matches!(cause, ChangeError::Cancelled));
    assert_eq!(fixture.read("a"), b"2");
}

#[test]
fn a_merge_that_cannot_be_signed_waits() {
    let fixture = busy();
    fixture.git(["config", "gpg.program", "false"]);
    fixture.git(["config", "commit.gpgSign", "true"]);
    let outcome = into(&fixture, &Destination::Head);
    assert_uncommitted(outcome, |cause| matches!(cause, ChangeError::Signing(_)));
}

/// The hook stands for whatever else the user does in the meantime.
#[test]
fn a_merge_that_others_interfere_with_makes_no_commit() {
    for (meanwhile, moved, waits) in [
        (
            "git update-ref refs/heads/main main~1",
            "refs/heads/main",
            true,
        ),
        ("git merge --abort", "MERGE_HEAD", false),
        (
            "git commit --quiet --no-verify --no-edit",
            "MERGE_HEAD",
            false,
        ),
    ] {
        let fixture = busy();
        fixture.hook("commit-msg", meanwhile);
        let error = into(&fixture, &Destination::Head).unwrap_err();
        let cause = match error {
            ChangeError::Uncommitted { cause, .. } if waits => *cause,
            error if !waits => error,
            error => panic!("{meanwhile}: {error:?}"),
        };
        assert!(
            matches!(&cause, ChangeError::RefMoved(name) if *name == ref_name(moved)),
            "{meanwhile}: {cause:?}",
        );
    }
}

/// The next commit would be proposed the message of the merge otherwise.
#[test]
fn a_hook_that_ends_a_merge_leaves_no_message_of_it() {
    for hook in ["pre-merge-commit", "commit-msg"] {
        let fixture = busy();
        fixture.hook(hook, "git merge --abort");
        let outcome = into(&fixture, &Destination::Head);
        assert!(
            matches!(outcome, Err(ChangeError::RefMoved(_))),
            "{outcome:?}",
        );
        assert!(!fixture.join(".git/MERGE_MSG").exists(), "{hook}");
    }
}

/// Giving the merge up would take them along.
#[test]
fn staged_changes_stop_a_merge_that_may_have_to_wait() {
    let fixture = busy();
    fixture.git(["add", "b"]);
    fixture.hook("commit-msg", "exit 1");
    let before = waiting(&fixture);
    let outcome = into(&fixture, &Destination::Head);
    assert!(
        matches!(&outcome, Err(ChangeError::StagedChanges(files)) if *files == paths(&["b"])),
        "{outcome:?}",
    );
    assert_eq!(waiting(&fixture), before);
}

#[test]
fn nothing_changes_if_nothing_can_say_that_the_merge_waits() {
    let fixture = busy();
    fixture.hook("commit-msg", "exit 1");
    fixture.write(".git/MERGE_MODE/file", "");
    fs::remove_file(fixture.join(".git/ORIG_HEAD")).ok();
    let before = state(&fixture, fixture.path());
    into(&fixture, &Destination::Head).unwrap_err();
    assert_eq!(state(&fixture, fixture.path()), before);
    assert!(!fixture.join(".git/MERGE_HEAD").exists());
}

#[test]
fn the_hook_does_not_run_where_no_merge_is_checked_out() {
    let fixture = conflicting();
    fixture.hook("pre-merge-commit", "exit 1");
    let outcome = into(&fixture, &Destination::Head).unwrap();
    assert!(matches!(outcome, MergeOutcome::Conflicts(_)), "{outcome:?}");
    let fixture = diverged();
    fixture.hook("pre-merge-commit", "exit 1");
    let outcome = into(&fixture, &other()).unwrap();
    assert!(matches!(outcome, MergeOutcome::Merged(_)), "{outcome:?}");
    fixture.git(["switch", "--quiet", "--detach", "theirs~1"]);
    let source = "refs/heads/theirs";
    let outcome = run(&fixture, source, &Destination::Head, FastForward::Allow);
    assert!(matches!(outcome, Ok(MergeOutcome::FastForwarded(_))));
}
