use super::{CommitRequest, Committed, Position, commit};
use crate::{
    ChangeError, HookFailure, HookName, HookOutcome, Unfinished,
    testing::{copy, log, new_fixture, open, revision},
};
use bstr::ByteSlice;
use gitgrs_fixture::Fixture;
use gitgrs_git::{Identity, Signature, Timestamp};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

mod encoding;
mod hooks;
mod message;
mod parents;
mod seen;
mod series;
mod signing;

const WHO: &str = "A U Thor <author@example.com>";

fn request(message: &str) -> CommitRequest {
    CommitRequest {
        message: message.to_owned(),
        ..CommitRequest::default()
    }
}

/// Replace the commit that is checked out now.
fn amend(fixture: &Fixture, message: &str) -> CommitRequest {
    CommitRequest {
        position: Position::Replacing(revision(fixture, "HEAD")),
        ..request(message)
    }
}

fn run(fixture: &Fixture, request: &CommitRequest) -> Result<Committed, ChangeError> {
    let outcome = commit(&open(fixture), request, &Cancel::default());
    assert_eq!(fixture.git(["fsck", "--strict", "--no-dangling"]), "");
    outcome
}

fn stage(fixture: &Fixture, path: &str, content: &str) {
    fixture.write(path, content);
    fixture.git(["add", path]);
}

fn raw(fixture: &Fixture, name: &str) -> String {
    fixture.git(["cat-file", "commit", name])
}

fn show(fixture: &Fixture, format: &str) -> String {
    fixture.git(["show", "--no-patch", &format!("--format={format}"), "HEAD"])
}

fn someone() -> Signature {
    Signature {
        identity: Identity {
            name: "Ana É".into(),
            email: "ana@example.com".into(),
        },
        timestamp: Timestamp {
            seconds: 1_600_000_000,
            offset_seconds: -5400,
        },
    }
}

/// A merge, a cherry-pick or a revert that stopped at a conflict in `file`, which
/// is resolved and staged.
fn resolved(arguments: &[&str]) -> Fixture {
    let fixture = new_fixture();
    fixture.commit_file("file", "1", "first");
    fixture.git(["switch", "--quiet", "--create", "other"]);
    fixture.write("file", "2");
    fixture.git([
        "commit",
        "--quiet",
        "--all",
        "--message=picked",
        "--author=P <p@x>",
    ]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("file", "3", "third");
    fixture.try_git_in(fixture.path(), arguments);
    stage(&fixture, "file", "4");
    fixture
}

fn state_files(fixture: &Fixture) -> Vec<&'static str> {
    let names = [
        "MERGE_HEAD",
        "MERGE_MODE",
        "MERGE_MSG",
        "SQUASH_MSG",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "AUTO_MERGE",
    ];
    let exists = |name: &&str| fixture.join(".git").join(name).exists();
    names.into_iter().filter(exists).collect()
}

#[test]
fn the_first_commit_has_no_parent_and_starts_the_logs() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    stage(&fixture, "b/c", "2");
    let committed = run(&fixture, &request("subject \n\n\nbody\n")).unwrap();
    assert_eq!(committed.commit, revision(&fixture, "main"));
    assert_eq!(committed.hook, HookOutcome::Absent);
    assert_eq!(
        show(&fixture, "%P|%an <%ae>|%cn <%ce>|%B"),
        format!("|{WHO}|{WHO}|subject\n\nbody"),
    );
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
    let entry = [format!("{WHO}\tcommit (initial): subject")];
    assert_eq!(log(&fixture, "HEAD"), entry);
    assert_eq!(log(&fixture, "refs/heads/main"), entry);
}

#[test]
fn a_later_commit_adds_one_entry_to_each_log() {
    let fixture = new_fixture();
    let first = fixture.commit("first");
    stage(&fixture, "a", "1");
    fixture.write("b", "not staged");
    run(&fixture, &request("second")).unwrap();
    assert_eq!(show(&fixture, "%P"), first);
    assert_eq!(fixture.git(["status", "--porcelain"]), "?? b");
    for name in ["HEAD", "refs/heads/main"] {
        let log = log(&fixture, name);
        assert_eq!(log.len(), 2, "{name}");
        assert_eq!(log[1], format!("{WHO}\tcommit: second"));
    }
}

#[test]
fn a_detached_head_moves_by_itself() {
    let fixture = new_fixture();
    let first = fixture.commit("first");
    fixture.git(["checkout", "--quiet", "--detach"]);
    stage(&fixture, "a", "1");
    run(&fixture, &request("second")).unwrap();
    assert_eq!(
        fixture.git(["rev-parse", "main", "HEAD~1"]),
        format!("{first}\n{first}"),
    );
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
}

#[test]
fn nothing_new_is_no_commit_unless_it_is_asked_for() {
    let fixture = new_fixture();
    let outcome = run(&fixture, &request("empty"));
    assert!(matches!(outcome, Err(ChangeError::NothingToCommit)));
    let allowed = CommitRequest {
        allow_empty: true,
        ..request("empty")
    };
    run(&fixture, &allowed).unwrap();
    let outcome = run(&fixture, &request("empty"));
    assert!(matches!(outcome, Err(ChangeError::NothingToCommit)));
    run(&fixture, &allowed).unwrap();
    assert_eq!(fixture.git(["rev-list", "--count", "HEAD"]), "2");
}

#[test]
fn a_message_of_white_space_is_none() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    let outcome = run(&fixture, &request(" \n\t"));
    assert!(matches!(outcome, Err(ChangeError::EmptyMessage)));
}

#[test]
fn the_author_can_be_somebody_else() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    let request = CommitRequest {
        author: Some(someone()),
        sign_off: true,
        ..request("subject")
    };
    run(&fixture, &request).unwrap();
    let raw = raw(&fixture, "HEAD");
    assert!(
        raw.contains("\nauthor Ana É <ana@example.com> 1600000000 -0130\n"),
        "{raw}",
    );
    assert!(raw.contains(&format!("\ncommitter {WHO} ")), "{raw}");
    assert!(
        raw.ends_with(&format!("\n\nsubject\n\nSigned-off-by: {WHO}")),
        "{raw}",
    );
}

#[test]
fn a_name_with_reserved_characters_commits_as_with_git() {
    let fixture = new_fixture();
    fixture.git(["config", "user.name", "John <J> Smith"]);
    stage(&fixture, "a", "1");
    run(&fixture, &request("first")).unwrap();
    assert_eq!(show(&fixture, "%an|%cn"), "John J Smith|John J Smith");
}

#[test]
fn nobody_can_commit_without_a_name() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    fixture.git(["config", "user.name", ""]);
    let outcome = run(&fixture, &request("subject"));
    assert!(matches!(outcome, Err(ChangeError::MissingIdentity(_))));
}

#[test]
fn a_conflict_cannot_be_committed() {
    let fixture = resolved(&["merge", "other"]);
    fixture.git(["checkout", "--quiet", "--merge", "file"]);
    let outcome = run(&fixture, &request("merge"));
    assert!(matches!(outcome, Err(ChangeError::Unresolved(paths)) if paths == ["file".into()]));
    assert_eq!(
        state_files(&fixture),
        ["MERGE_HEAD", "MERGE_MODE", "MERGE_MSG", "AUTO_MERGE"],
    );
}

#[test]
fn a_commit_finishes_a_merge() {
    let fixture = resolved(&["merge", "other"]);
    let parents = fixture.git(["rev-parse", "main", "other"]);
    run(&fixture, &request("merged")).unwrap();
    assert_eq!(show(&fixture, "%P"), parents.replace('\n', " "));
    assert_eq!(state_files(&fixture), [""; 0]);
    assert_eq!(
        log(&fixture, "HEAD").pop(),
        Some(format!("{WHO}\tcommit (merge): merged")),
    );
}

#[test]
fn a_merge_that_keeps_every_file_is_still_a_commit() {
    let fixture = resolved(&["merge", "other"]);
    stage(&fixture, "file", "3");
    run(&fixture, &request("merged")).unwrap();
    assert_eq!(show(&fixture, "%p").split(' ').count(), 2);
}

#[test]
fn a_commit_finishes_a_cherry_pick_in_the_name_of_its_author() {
    let fixture = resolved(&["cherry-pick", "other"]);
    let date = fixture.git(["show", "--no-patch", "--format=%ad", "other"]);
    run(&fixture, &request("picked")).unwrap();
    assert_eq!(
        show(&fixture, "%an <%ae>|%cn <%ce>|%ad"),
        format!("P <p@x>|{WHO}|{date}"),
    );
    assert_eq!(state_files(&fixture), [""; 0]);
    let entry = format!("{WHO}\tcommit (cherry-pick): picked");
    assert_eq!(log(&fixture, "HEAD").pop(), Some(entry));
}

#[test]
fn a_commit_finishes_a_revert() {
    let fixture = resolved(&["revert", "HEAD~1"]);
    run(&fixture, &request("reverted")).unwrap();
    assert_eq!(state_files(&fixture), [""; 0]);
    assert_eq!(show(&fixture, "%an <%ae>"), WHO);
}

#[test]
fn amending_the_first_commit_keeps_its_author_and_gives_it_no_parent() {
    let fixture = new_fixture();
    fixture.write("a", "1");
    fixture.git(["add", "a"]);
    fixture.git([
        "commit",
        "--quiet",
        "--message=old",
        "--author=Old <o@x>",
        "--date=@7 +0100",
    ]);
    fixture.git(["config", "user.name", "New"]);
    stage(&fixture, "b", "2");
    run(&fixture, &amend(&fixture, "new")).unwrap();
    assert_eq!(
        show(&fixture, "%P|%an <%ae> %ad|%cn|%B"),
        "|Old <o@x> Thu Jan 1 01:00:07 1970 +0100|New|new",
    );
    assert_eq!(fixture.git(["ls-tree", "--name-only", "HEAD"]), "a\nb");
    assert_eq!(
        log(&fixture, "HEAD").pop().unwrap(),
        "New <author@example.com>\tcommit (amend): new",
    );
}

#[test]
fn amending_a_merge_keeps_its_parents_and_its_other_headers() {
    let fixture = resolved(&["merge", "other"]);
    fixture.git(["commit", "--quiet", "--message=merge"]);
    let parents = show(&fixture, "%P");
    let (header, message) = raw(&fixture, "HEAD")
        .split_once("\n\n")
        .map(|(header, message)| (header.to_owned(), message.to_owned()))
        .unwrap();
    fixture.write(
        "commit",
        format!("{header}\ngpgsig old\n more\nkept value\n\n{message}\n"),
    );
    let id = fixture.git(["hash-object", "-t", "commit", "-w", "commit"]);
    fixture.git(["reset", "--quiet", "--soft", &id]);
    run(&fixture, &amend(&fixture, "only the message")).unwrap();
    assert_eq!(show(&fixture, "%P"), parents);
    let raw = raw(&fixture, "HEAD");
    assert!(raw.contains("\nkept value\n"), "{raw}");
    assert!(!raw.contains("gpgsig"), "{raw}");
}

#[test]
fn a_commit_with_an_odd_signature_can_be_amended() {
    let fixture = new_fixture();
    fixture.commit("first");
    let odd = "A B <a@b 1700000000 +0700";
    fixture.sign(odd, odd);
    fixture.git(["config", "fsck.badEmail", "ignore"]);
    run(&fixture, &amend(&fixture, "new")).unwrap();
    assert_eq!(
        show(&fixture, "%an <%ae> %ad|%B"),
        "A B <a@b> Wed Nov 15 05:13:20 2023 +0700|new",
    );
}

#[test]
fn there_has_to_be_a_finished_commit_to_amend() {
    let elsewhere = new_fixture();
    elsewhere.commit("first");
    let outcome = run(&new_fixture(), &amend(&elsewhere, "text"));
    assert!(matches!(outcome, Err(ChangeError::NoCommitYet)));
    for (arguments, unfinished) in [
        (["merge", "other"], Unfinished::Merge),
        (["cherry-pick", "other"], Unfinished::CherryPick),
    ] {
        let fixture = resolved(&arguments);
        let outcome = run(&fixture, &amend(&fixture, "text"));
        assert!(matches!(outcome, Err(ChangeError::Unfinished(what)) if what == unfinished));
    }
}

#[test]
fn a_message_is_stored_in_the_configured_encoding() {
    let fixture = new_fixture();
    fixture.git(["config", "i18n.commitEncoding", "KOI8-R"]);
    stage(&fixture, "a", "1");
    fixture.hook("commit-msg", r#"cp "$1" seen; echo >> "$1""#);
    run(&fixture, &request("Тема\n\nтекст")).unwrap();
    assert_eq!(
        log(&fixture, "HEAD"),
        [format!("{WHO}\tcommit (initial): Тема")],
    );
    let bytes = b"\xf4\xc5\xcd\xc1\n\n\xd4\xc5\xcb\xd3\xd4\n";
    assert_eq!(fixture.read("seen").as_bstr(), bytes.as_bstr());
    fixture.git(["config", "--unset", "i18n.commitEncoding"]);
    assert_eq!(show(&fixture, "%e|%B"), "KOI8-R|Тема\n\nтекст");
}

#[test]
fn a_message_that_the_encoding_cannot_hold_is_refused() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    for (encoding, message) in [
        ("KOI8-R", "漢字"),
        ("none-such", "text"),
        ("UTF-16", "text"),
    ] {
        fixture.git(["config", "i18n.commitEncoding", encoding]);
        let outcome = run(&fixture, &request(message));
        assert!(
            matches!(&outcome, Err(ChangeError::Encoding(named)) if named == encoding),
            "{outcome:?}",
        );
    }
    fixture.git(["config", "i18n.commitEncoding", "utf8"]);
    run(&fixture, &request("漢字")).unwrap();
    assert!(!raw(&fixture, "HEAD").contains("encoding"));
}

#[test]
fn a_hook_that_fails_stops_the_commit() {
    for (hook, name) in [
        ("pre-commit", HookName::PreCommit),
        ("commit-msg", HookName::CommitMsg),
    ] {
        let fixture = new_fixture();
        let first = fixture.commit("first");
        stage(&fixture, "a", "1");
        fixture.hook(hook, "echo no; exit 1");
        let Err(ChangeError::Hook(failure)) = run(&fixture, &request("second")) else {
            panic!("{hook} is ignored");
        };
        let expected = HookFailure {
            hook: name,
            output: "no\n".to_owned(),
        };
        assert_eq!(failure, expected);
        assert_eq!(fixture.git(["rev-parse", "HEAD"]), first);
        let skipping = CommitRequest {
            skip_hooks: true,
            ..request("second")
        };
        run(&fixture, &skipping).unwrap();
    }
}

#[test]
fn a_hook_can_stage_more_and_change_the_message() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    fixture.hook("pre-commit", r#"echo "$GIT_AUTHOR_NAME $GIT_AUTHOR_EMAIL" > b; echo "$GIT_AUTHOR_DATE" > date; git add b"#);
    fixture.hook("commit-msg", r#"echo "hook: $(cat "$1")" > "$1""#);
    let request = CommitRequest {
        author: Some(someone()),
        ..request("subject")
    };
    run(&fixture, &request).unwrap();
    assert_eq!(fixture.git(["show", "HEAD:b"]), "Ana É ana@example.com");
    assert_eq!(fixture.read("date"), b"@1600000000 -0130\n");
    assert_eq!(show(&fixture, "%B"), "hook: subject");
    assert_eq!(
        log(&fixture, "HEAD").pop(),
        Some(format!("{WHO}\tcommit (initial): hook: subject")),
    );
}

#[test]
fn what_a_hook_writes_is_cleaned_and_logged_as_by_git() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    let script = r#"printf '\n\nhooked \n\n\n# %s\t\n\n' "$(cat "$1")" > "$1""#;
    fixture.hook("commit-msg", script);
    let reference = Fixture::empty_directory();
    copy(&fixture, &reference);
    reference.git(["commit", "--quiet", "--message=subject"]);
    run(&fixture, &request("subject")).unwrap();
    assert_eq!(show(&fixture, "%B|"), "hooked\n\n# subject\n|");
    assert_eq!(show(&fixture, "%B|"), show(&reference, "%B|"));
    assert_eq!(log(&fixture, "HEAD"), log(&reference, "HEAD"));
}

#[test]
fn a_hook_can_empty_the_message_to_stop_the_commit() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    fixture.hook("commit-msg", r#"echo > "$1""#);
    let outcome = run(&fixture, &request("subject"));
    assert!(matches!(outcome, Err(ChangeError::EmptyMessage)));
}

#[test]
fn the_last_hook_sees_the_commit_and_cannot_undo_it() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    fixture.hook("post-commit", "git log --format=%s; exit 1");
    let committed = run(&fixture, &request("subject")).unwrap();
    let failure = HookFailure {
        hook: HookName::PostCommit,
        output: "subject\n".to_owned(),
    };
    assert_eq!(committed.hook, HookOutcome::Failed(failure));
}

/// The hook stands for another program that commits at the wrong moment.
#[test]
fn a_branch_that_moved_meanwhile_is_left_where_it_is() {
    let fixture = new_fixture();
    fixture.commit("first");
    stage(&fixture, "a", "1");
    fixture.hook(
        "commit-msg",
        "git update-ref HEAD $(git commit-tree -p HEAD -m other HEAD^{tree})",
    );
    let outcome = run(&fixture, &request("mine"));
    assert!(
        matches!(&outcome, Err(ChangeError::RefMoved(name)) if name.as_bstr() == "refs/heads/main"),
        "{outcome:?}",
    );
    assert_eq!(show(&fixture, "%B"), "other");
}

#[test]
fn a_linked_worktree_commits_to_its_own_branch() {
    let fixture = new_fixture();
    let first = fixture.commit("first");
    fixture.git(["worktree", "add", "--quiet", "-b", "linked", "tree"]);
    fixture.hook("pre-commit", "echo 2 > b; git add b");
    fixture.write("tree/a", "1");
    fixture.git_in(&fixture.join("tree"), ["add", "a"]);
    let repository = gitgrs_git::Repository::open(&fixture.join("tree")).unwrap();
    commit(&repository, &request("linked"), &Cancel::default()).unwrap();
    assert_eq!(fixture.git(["ls-tree", "--name-only", "linked"]), "a\nb");
    assert_eq!(fixture.git(["rev-parse", "main"]), first);
}

#[test]
fn a_cancelled_commit_changes_nothing() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    let cancel = Cancel::default();
    cancel.cancel();
    let outcome = commit(&open(&fixture), &request("subject"), &cancel);
    assert!(matches!(outcome, Err(ChangeError::Cancelled)));
    assert!(!fixture.join(".git/refs/heads/main").exists());
}
