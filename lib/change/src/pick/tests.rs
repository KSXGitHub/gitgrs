use super::{PickOutcome, cherry_pick, revert};
use crate::{
    ChangeError, Destination, HookOutcome, Unfinished, checkout_conflicts,
    testing::{branch, copy, files, log, new_fixture, open, revision, state},
    unfinished,
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::fs;

const WHO: &str = "A U Thor <author@example.com>";

/// `theirs` has a commit by somebody else, which adds `c`. `main` is checked out.
fn diverged() -> Fixture {
    let fixture = new_fixture();
    fixture.commit_file("a", "1\n", "first");
    fixture.git(["branch", "other"]);
    fixture.git(["switch", "--quiet", "--create", "theirs"]);
    fixture.write("c", "1\n");
    fixture.git(["add", "c"]);
    let author = "--author=Some Body <some@example.com>";
    let date = "--date=1234567890 +0300";
    fixture.git([
        "commit",
        "--quiet",
        author,
        date,
        "--message=Add c\n\nBecause.\n",
    ]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("b", "1\n", "add b");
    fixture
}

fn pick(fixture: &Fixture, name: &str, to: &Destination) -> Result<PickOutcome, ChangeError> {
    let commit = revision(fixture, name);
    cherry_pick(&open(fixture), commit, to, &Cancel::default())
}

fn undo(fixture: &Fixture, name: &str) -> Result<PickOutcome, ChangeError> {
    let commit = revision(fixture, name);
    revert(
        &open(fixture),
        commit,
        &Destination::Head,
        &Cancel::default(),
    )
}

fn show(fixture: &Fixture, name: &str) -> String {
    fixture.git([
        "show",
        "--no-patch",
        "--format=%P|%an <%ae> %ad|%cn|%B",
        "--date=raw",
        name,
    ])
}

#[test]
fn a_cherry_pick_keeps_the_author_the_date_and_the_message() {
    let fixture = diverged();
    fixture.hook("pre-commit", "exit 1");
    fixture.hook("post-commit", "echo done");
    let parent = fixture.git(["rev-parse", "main"]);
    let PickOutcome::Committed(committed) = pick(&fixture, "theirs", &Destination::Head).unwrap()
    else {
        panic!("not committed");
    };
    assert_eq!(committed.commit, revision(&fixture, "main"));
    assert_eq!(
        committed.hook,
        HookOutcome::Passed {
            output: "done\n".to_owned()
        },
    );
    let person = "Some Body <some@example.com> 1234567890 +0300";
    let expected = format!("{parent}|{person}|A U Thor|Add c\n\nBecause.");
    assert_eq!(show(&fixture, "HEAD"), expected);
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
    assert_eq!(fixture.read("c"), b"1\n");
    let entry = format!("{WHO}\tcherry-pick: Add c");
    assert_eq!(log(&fixture, "HEAD").pop(), Some(entry));
}

#[test]
fn a_commit_with_an_odd_signature_can_be_picked_and_reverted() {
    let fixture = diverged();
    fixture.git(["switch", "--quiet", "theirs"]);
    let odd = "Some Body <some@example.com 1234567890 +0300";
    fixture.sign(odd, odd);
    fixture.git(["switch", "--quiet", "main"]);
    let parent = fixture.git(["rev-parse", "main"]);
    let outcome = pick(&fixture, "theirs", &Destination::Head).unwrap();
    assert!(matches!(outcome, PickOutcome::Committed(_)), "{outcome:?}");
    let person = "Some Body <some@example.com> 1234567890 +0300";
    let expected = format!("{parent}|{person}|A U Thor|Add c\n\nBecause.");
    assert_eq!(show(&fixture, "HEAD"), expected);
    fixture.sign(odd, odd);
    let outcome = undo(&fixture, "HEAD").unwrap();
    assert!(matches!(outcome, PickOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(fixture.git(["ls-files"]), "a\nb");
}

#[test]
fn a_cherry_pick_onto_another_branch_leaves_the_working_directory_alone() {
    let fixture = diverged();
    fixture.hook("post-commit", "echo done");
    fixture.write("c", "mine");
    let before = state(&fixture, fixture.path());
    let outcome = pick(&fixture, "theirs", &Destination::Branch(branch("other"))).unwrap();
    assert!(matches!(outcome, PickOutcome::Committed(new) if new.hook == HookOutcome::Absent));
    assert_eq!(state(&fixture, fixture.path()), before);
    assert_eq!(fixture.git(["ls-tree", "--name-only", "other"]), "a\nc");
}

#[test]
fn the_bytes_of_the_message_and_their_encoding_are_kept() {
    let fixture = diverged();
    fixture.git(["switch", "--quiet", "theirs"]);
    fixture.write("message", b"caf\xe9 \n\n\nencore\n");
    fixture.write("d", "1");
    fixture.git(["add", "d"]);
    let encoding = "i18n.commitEncoding=ISO-8859-1";
    let message = ["--cleanup=verbatim", "--file=message"];
    fixture.git([&["-c", encoding, "commit", "--quiet"], &message[..]].concat());
    fixture.git(["switch", "--quiet", "main"]);
    fixture.hook("prepare-commit-msg", r#"cat "$1" > seen"#);
    pick(&fixture, "theirs", &Destination::Head).unwrap();
    let raw = fixture.git(["log", "-1", "--format=%e|%B|"]);
    assert_eq!(raw, "ISO-8859-1|café \n\n\nencore\n|");
}

#[test]
fn a_change_that_is_there_already_makes_no_commit() {
    let fixture = diverged();
    pick(&fixture, "theirs", &Destination::Head).unwrap();
    let before = state(&fixture, fixture.path());
    let outcome = pick(&fixture, "theirs", &Destination::Head).unwrap();
    assert!(matches!(outcome, PickOutcome::Empty));
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn a_merge_is_neither_picked_nor_reverted() {
    let fixture = diverged();
    fixture.git(["merge", "--quiet", "--no-edit", "theirs"]);
    let commit = revision(&fixture, "HEAD");
    for outcome in [
        pick(&fixture, "HEAD", &Destination::Head),
        undo(&fixture, "HEAD"),
    ] {
        assert!(matches!(outcome, Err(ChangeError::MergeCommit(merge)) if merge == commit));
    }
}

/// A commit without a parent adds all its files.
#[test]
fn the_first_commit_can_be_picked_and_reverted() {
    let fixture = diverged();
    undo(&fixture, "main~1").unwrap();
    assert_eq!(fixture.git(["ls-files"]), "b");
    pick(&fixture, "theirs~1", &Destination::Head).unwrap();
    assert_eq!(fixture.git(["ls-files"]), "a\nb");
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
}

#[test]
fn a_local_change_in_the_way_stops_a_cherry_pick() {
    let fixture = diverged();
    fixture.write("c", "mine");
    let before = state(&fixture, fixture.path());
    let outcome = pick(&fixture, "theirs", &Destination::Head);
    assert!(matches!(outcome, Err(ChangeError::Collisions(_))));
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn prepare_commit_msg_can_change_a_cherry_pick_and_a_revert() {
    let fixture = diverged();
    let script = r#"printf '\nhook: %s \n\n\n' "$(cat "$1")" > "$1""#;
    fixture.hook("prepare-commit-msg", script);
    pick(&fixture, "theirs", &Destination::Head).unwrap();
    let message = fixture.git(["log", "-1", "--format=%B|"]);
    assert_eq!(message, "hook: Add c\n\nBecause.\n|");
    undo(&fixture, "HEAD").unwrap();
    let log = log(&fixture, "HEAD");
    assert!(log.ends_with(&[
        format!("{WHO}\tcherry-pick: hook: Add c"),
        format!("{WHO}\trevert: hook: Revert \"hook: Add c\""),
    ]));
}

/// What git would take for an operation in progress, and the message of the next commit.
fn waiting(fixture: &Fixture) -> String {
    let read = |name: &str| fs::read_to_string(fixture.join(".git").join(name)).ok();
    let files = ["AUTO_MERGE", "CHERRY_PICK_HEAD", "MERGE_MSG"].map(read);
    format!("{}{files:?}", state(fixture, fixture.path()))
}

#[test]
fn a_cherry_pick_or_a_revert_that_a_hook_refuses_waits_as_with_git() {
    for operation in ["cherry-pick", "revert"] {
        let fixture = diverged();
        fixture.hook("prepare-commit-msg", "echo work > c; exit 1");
        fixture.write("a", "by the user\n");
        fixture.git(["tag", "picked", "theirs"]);
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        let (outcome, expected) = if operation == "revert" {
            reference.try_git_in(reference.path(), ["revert", "--no-edit", "HEAD"]);
            (undo(&fixture, "HEAD"), Unfinished::Revert)
        } else {
            reference.try_git_in(reference.path(), ["cherry-pick", "picked"]);
            (
                pick(&fixture, "picked", &Destination::Head),
                Unfinished::CherryPick,
            )
        };
        assert!(
            matches!(
                &outcome,
                Err(ChangeError::Uncommitted { cause, operation })
                    if *operation == expected && matches!(**cause, ChangeError::Hook(_)),
            ),
            "{outcome:?}",
        );
        assert_eq!(waiting(&fixture), waiting(&reference), "{operation}");
        // Git itself forgets that it was a revert.
        assert_eq!(unfinished(&open(&fixture)), Some(expected));
    }
}

#[test]
fn the_message_hooks_see_a_cherry_pick_and_a_revert_as_with_git() {
    for operation in ["cherry-pick", "revert"] {
        let fixture = diverged();
        let script = r#"echo "$(basename "$1") $2 $(git diff --cached --name-only)" > .git/seen
                        cat "$1" >> .git/seen; echo "hook" >> "$1""#;
        fixture.hook("prepare-commit-msg", script);
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        let outcome = if operation == "revert" {
            reference.git(["revert", "--no-edit", "HEAD"]);
            undo(&fixture, "HEAD")
        } else {
            reference.git(["cherry-pick", "theirs"]);
            pick(&fixture, "theirs", &Destination::Head)
        };
        assert!(matches!(outcome, Ok(PickOutcome::Committed(_))));
        assert_eq!(fixture.read(".git/seen"), reference.read(".git/seen"));
        let describe = |fixture: &Fixture| fixture.git(["log", "-1", "--format=%an %ad %T %P %B|"]);
        if operation == "cherry-pick" {
            assert_eq!(describe(&fixture), describe(&reference));
        }
        assert_eq!(unfinished(&open(&fixture)), None);
        assert_eq!(fixture.git(["status", "--porcelain"]), "");
    }
}

/// Nobody edits the message, so the user would have no way to satisfy the hook.
#[test]
fn commit_msg_has_no_say_about_a_cherry_pick_or_a_revert_as_with_git() {
    for (operation, other_hook) in [
        ("cherry-pick", None),
        ("cherry-pick", Some("prepare-commit-msg")),
        ("revert", None),
        ("revert", Some("prepare-commit-msg")),
    ] {
        let fixture = diverged();
        fixture.hook("commit-msg", "touch .git/asked; exit 1");
        if let Some(hook) = other_hook {
            fixture.hook(hook, "exit 0");
        }
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        let outcome = if operation == "revert" {
            reference.git(["revert", "--no-edit", "HEAD"]);
            undo(&fixture, "HEAD")
        } else {
            reference.git(["cherry-pick", "theirs"]);
            pick(&fixture, "theirs", &Destination::Head)
        };
        assert!(
            matches!(outcome, Ok(PickOutcome::Committed(_))),
            "{outcome:?}",
        );
        for fixture in [&fixture, &reference] {
            assert!(!fixture.join(".git/asked").exists(), "{operation}");
        }
        let describe = |fixture: &Fixture| fixture.git(["log", "-1", "--format=%an %T %P %B"]);
        assert_eq!(describe(&fixture), describe(&reference), "{operation}");
        assert_eq!(unfinished(&open(&fixture)), None);
        assert_eq!(files(fixture.path()), files(reference.path()));
    }
}

#[test]
fn commit_msg_has_no_say_about_a_cherry_pick_onto_another_branch_either() {
    let fixture = diverged();
    fixture.hook("commit-msg", "exit 1");
    let outcome = pick(&fixture, "theirs", &Destination::Branch(branch("other")));
    assert!(
        matches!(outcome, Ok(PickOutcome::Committed(_))),
        "{outcome:?}",
    );
}

#[test]
fn a_commit_without_a_message_is_picked_as_with_git() {
    for hook in [None, Some("exit 0"), Some(r#": > "$1""#)] {
        let fixture = diverged();
        fixture.git(["switch", "--quiet", "theirs"]);
        fixture.git([
            "commit",
            "--quiet",
            "--amend",
            "--allow-empty-message",
            "--message=",
        ]);
        fixture.git(["switch", "--quiet", "main"]);
        if let Some(script) = hook {
            fixture.hook("prepare-commit-msg", script);
        }
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        reference.git(["cherry-pick", "theirs"]);
        pick(&fixture, "theirs", &Destination::Head).unwrap();
        let describe = |fixture: &Fixture| fixture.git(["log", "-1", "--format=%an %T %P[%B]"]);
        assert_eq!(describe(&fixture), describe(&reference), "{hook:?}");
    }
}

#[test]
fn a_cherry_pick_that_was_refused_keeps_its_author() {
    let fixture = diverged();
    fixture.hook("prepare-commit-msg", "exit 1");
    let outcome = pick(&fixture, "theirs", &Destination::Head);
    assert!(
        matches!(outcome, Err(ChangeError::Uncommitted { .. })),
        "{outcome:?}",
    );
    fixture.hook("prepare-commit-msg", "exit 0");
    fixture.git(["commit", "--quiet", "--no-edit"]);
    let describe = |name: &str| fixture.git(["log", "-1", "--format=%an %ad %B", name]);
    assert_eq!(describe("HEAD"), describe("theirs"));
}

/// Revert three times over, here and with git.
#[test]
fn reverts_are_called_what_git_calls_them() {
    let fixture = diverged();
    fixture.git(["cherry-pick", "theirs"]);
    for _ in 0..4 {
        fixture.git(["revert", "--no-edit", "HEAD"]);
        let expected = fixture.git(["log", "-1", "--format=%an %T %B|%gs", "--walk-reflogs"]);
        fixture.git(["reset", "--quiet", "--hard", "HEAD~1"]);
        let outcome = undo(&fixture, "HEAD").unwrap();
        assert!(matches!(outcome, PickOutcome::Committed(_)));
        let actual = fixture.git(["log", "-1", "--format=%an %T %B|%gs", "--walk-reflogs"]);
        assert_eq!(actual, expected);
        assert_eq!(fixture.git(["status", "--porcelain"]), "");
    }
}

/// The user settles the conflict, and git makes the commit.
#[test]
fn a_cherry_pick_with_conflicts_is_finished_by_the_next_commit() {
    let fixture = diverged();
    fixture.commit_file("c", "2\n", "add another c");
    let id = revision(&fixture, "theirs");
    let PickOutcome::Conflicts(conflicts) = pick(&fixture, "theirs", &Destination::Head).unwrap()
    else {
        panic!("no conflict");
    };
    checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default()).unwrap();
    assert_eq!(
        fixture.git(["rev-parse", "CHERRY_PICK_HEAD"]),
        id.to_string(),
    );
    assert_eq!(fixture.git(["status", "--porcelain"]), "AA c");
    let message = String::from_utf8(fixture.read(".git/MERGE_MSG")).unwrap();
    assert_eq!(message, "Add c\n\nBecause.\n\n# Conflicts:\n#\tc\n");
    fixture.write("c", "3\n");
    fixture.git(["add", "c"]);
    fixture.git(["commit", "--quiet", "--cleanup=strip", "--no-edit"]);
    assert!(show(&fixture, "HEAD").contains("|Some Body <some@example.com> 1234567890 +0300|"));
}

#[test]
fn a_revert_with_conflicts_says_so_to_git() {
    let fixture = diverged();
    fixture.commit_file("b", "2\n", "change b");
    let id = revision(&fixture, "HEAD~1");
    let PickOutcome::Conflicts(conflicts) = undo(&fixture, "HEAD~1").unwrap() else {
        panic!("no conflict");
    };
    checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default()).unwrap();
    assert_eq!(fixture.git(["rev-parse", "REVERT_HEAD"]), id.to_string());
    assert_eq!(fixture.git(["status", "--porcelain"]), "UD b");
    let message = String::from_utf8(fixture.read(".git/MERGE_MSG")).unwrap();
    let expected = format!("Revert \"add b\"\n\nThis reverts commit {id}.\n\n# Conflicts:\n#\tb\n");
    assert_eq!(message, expected);
}
