use super::{FastForward, MergeOutcome, MergeSource, merge};
use crate::{
    ChangeError, Conflicts, Destination, HookFailure, HookName, HookOutcome, checkout_conflicts,
    testing::{branch, commit_id, files, log, new_fixture, open, ref_name, revision, state},
};
use gitgrs_fixture::Fixture;
use gitgrs_git::{FileMode, Source};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    fs::{self, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
};

mod hooks;
mod like_git;
mod markers;
mod message;

const WHO: &str = "A U Thor <author@example.com>";

/// `theirs` adds `c` to the first commit, and both `main` and `other` add `b`.
/// `main` is checked out.
fn diverged() -> Fixture {
    let fixture = new_fixture();
    fixture.commit_file("a", "1", "first");
    fixture.git(["switch", "--quiet", "--create", "theirs"]);
    fixture.commit_file("c", "1", "add c");
    fixture.git(["switch", "--quiet", "--create", "other", "main"]);
    fixture.commit_file("b", "1", "add b");
    fixture.git(["branch", "--quiet", "--force", "main"]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture
}

/// As [`diverged`], where `theirs` changes `b` as well, in a way that conflicts.
fn conflicting() -> Fixture {
    let fixture = diverged();
    fixture.git(["switch", "--quiet", "theirs"]);
    fixture.commit_file("b", "2", "add another b");
    fixture.git(["switch", "--quiet", "main"]);
    fixture
}

fn run(
    fixture: &Fixture,
    source: &str,
    destination: &Destination,
    fast_forward: FastForward,
) -> Result<MergeOutcome, ChangeError> {
    let source = MergeSource::Ref(ref_name(source));
    merge(
        &open(fixture),
        &source,
        destination,
        fast_forward,
        &Cancel::default(),
    )
}

fn into(fixture: &Fixture, destination: &Destination) -> Result<MergeOutcome, ChangeError> {
    run(
        fixture,
        "refs/heads/theirs",
        destination,
        FastForward::Never,
    )
}

fn conflicts(fixture: &Fixture, destination: &Destination) -> Conflicts {
    match into(fixture, destination) {
        Ok(MergeOutcome::Conflicts(conflicts)) => conflicts,
        outcome => panic!("{outcome:?}"),
    }
}

fn other() -> Destination {
    Destination::Branch(branch("other"))
}

fn show(fixture: &Fixture, name: &str) -> String {
    fixture.git(["show", "--no-patch", "--format=%P|%an <%ae>|%cn|%B", name])
}

#[test]
fn a_clean_merge_is_committed_and_checked_out() {
    let fixture = diverged();
    let parents = fixture
        .git(["rev-parse", "main", "theirs"])
        .replace('\n', " ");
    let ours = fixture.git(["rev-parse", "main"]);
    let MergeOutcome::Merged(committed) = into(&fixture, &Destination::Head).unwrap() else {
        panic!("not merged");
    };
    assert_eq!(committed.commit, revision(&fixture, "main"));
    assert_eq!(committed.hook, HookOutcome::Absent);
    let expected = format!("{parents}|{WHO}|A U Thor|Merge branch 'theirs'");
    assert_eq!(show(&fixture, "HEAD"), expected);
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
    assert_eq!(fixture.read("c"), b"1");
    assert_eq!(fixture.git(["rev-parse", "ORIG_HEAD"]), ours);
    for name in ["HEAD", "refs/heads/main"] {
        let entry = format!("{WHO}\tmerge theirs: Merge made by the 'ort' strategy.");
        assert_eq!(log(&fixture, name).pop(), Some(entry));
    }
}

#[test]
fn a_merge_into_another_branch_leaves_the_working_directory_alone() {
    let fixture = diverged();
    fixture.write("c", "mine");
    fixture.write("a", "mine");
    let before = state(&fixture, fixture.path());
    let parents = fixture
        .git(["rev-parse", "other", "theirs"])
        .replace('\n', " ");
    let outcome = into(&fixture, &other()).unwrap();
    assert!(matches!(outcome, MergeOutcome::Merged(_)));
    assert_eq!(state(&fixture, fixture.path()), before);
    let expected = format!("{parents}|{WHO}|A U Thor|Merge branch 'theirs' into other");
    assert_eq!(show(&fixture, "other"), expected);
    assert_eq!(fixture.git(["ls-tree", "--name-only", "other"]), "a\nb\nc");
    assert!(!fixture.join(".git/ORIG_HEAD").exists());
}

#[test]
fn a_branch_by_its_name_is_the_one_that_is_checked_out() {
    let fixture = diverged();
    let outcome = into(&fixture, &Destination::Branch(branch("main"))).unwrap();
    assert!(matches!(outcome, MergeOutcome::Merged(_)));
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
    assert_eq!(fixture.read("c"), b"1");
}

#[test]
fn a_conflict_is_described_and_changes_nothing() {
    let fixture = conflicting();
    fixture.write("b", "mine");
    for destination in [Destination::Head, other()] {
        let before = state(&fixture, fixture.path());
        let conflicts = conflicts(&fixture, &destination);
        assert_eq!(state(&fixture, fixture.path()), before);
        let [file] = conflicts.files.as_slice() else {
            panic!("{conflicts:?}");
        };
        assert_eq!(file.path, "b".into());
        assert_eq!(file.base, None);
        assert_eq!(file.ours.as_ref().unwrap().mode, FileMode::Regular);
        assert_ne!(file.ours, file.theirs);
    }
}

#[test]
fn a_commit_that_is_there_already_is_not_merged_again() {
    let fixture = diverged();
    into(&fixture, &Destination::Head).unwrap();
    for fast_forward in [FastForward::Allow, FastForward::Never] {
        for source in ["refs/heads/theirs", "refs/heads/main"] {
            let outcome = run(&fixture, source, &Destination::Head, fast_forward).unwrap();
            assert!(matches!(outcome, MergeOutcome::AlreadyUpToDate));
        }
    }
}

#[test]
fn a_branch_without_commits_of_its_own_moves_if_it_may() {
    for destination in [Destination::Head, Destination::Branch(branch("base"))] {
        let fixture = diverged();
        fixture.git(["branch", "base", "main~1"]);
        fixture.git(["reset", "--quiet", "--hard", "main~1"]);
        let source = "refs/heads/theirs";
        let outcome = run(&fixture, source, &destination, FastForward::Allow).unwrap();
        let MergeOutcome::FastForwarded(moved) = outcome else {
            panic!("{outcome:?}");
        };
        let name = if destination == Destination::Head {
            "main"
        } else {
            "base"
        };
        assert_eq!(moved.commit, revision(&fixture, "theirs"));
        assert_eq!(moved.commit, revision(&fixture, name));
        assert_eq!(fixture.git(["status", "--porcelain"]), "");
        let entry = format!("{WHO}\tmerge theirs: Fast-forward");
        assert_eq!(
            log(&fixture, &format!("refs/heads/{name}")).pop(),
            Some(entry),
        );
    }
}

#[test]
fn a_fast_forward_has_to_be_asked_for() {
    let fixture = diverged();
    fixture.git(["reset", "--quiet", "--hard", "main~1"]);
    let outcome = into(&fixture, &Destination::Head).unwrap();
    assert!(matches!(outcome, MergeOutcome::Merged(_)));
    assert_eq!(
        fixture.git(["rev-list", "--count", "--merges", "HEAD"]),
        "1",
    );
}

#[test]
fn a_local_change_in_the_way_stops_a_clean_merge() {
    let fixture = diverged();
    fixture.write("c", "mine");
    let before = state(&fixture, fixture.path());
    let outcome = into(&fixture, &Destination::Head);
    assert!(
        matches!(outcome, Err(ChangeError::Collisions(_))),
        "{outcome:?}",
    );
    assert_eq!(state(&fixture, fixture.path()), before);
}

/// The index is no part of the merge, so what is staged stays staged.
#[test]
fn local_changes_elsewhere_survive_a_clean_merge() {
    let fixture = diverged();
    fixture.write("a", "2");
    fixture.git(["add", "a"]);
    fixture.write("a", "3");
    into(&fixture, &Destination::Head).unwrap();
    assert_eq!(fixture.git(["status", "--porcelain"]), "MM a");
    assert_eq!(fixture.git(["show", "HEAD:a"]), "1");
}

#[test]
fn branches_without_a_common_commit_are_not_merged() {
    let fixture = diverged();
    fixture.git(["switch", "--quiet", "--orphan", "alien"]);
    fixture.commit_file("z", "1", "alien");
    let outcome = into(&fixture, &Destination::Head);
    assert!(matches!(outcome, Err(ChangeError::Unrelated)));
}

#[test]
fn commits_with_odd_signatures_can_be_merged() {
    let fixture = diverged();
    let odd = "A B <a@b 1700000000 +0700";
    for (name, file) in [("theirs", "d"), ("main", "e")] {
        fixture.git(["switch", "--quiet", name]);
        fixture.sign(odd, odd);
        fixture.commit_file(file, "1", "above it");
        fixture.sign(odd, odd);
    }
    let outcome = into(&fixture, &Destination::Head);
    assert!(
        matches!(outcome, Ok(MergeOutcome::Merged(_))),
        "{outcome:?}",
    );
    assert_eq!(fixture.git(["ls-files"]), "a\nb\nc\nd\ne");
}

/// Two branches that were merged into each other have two common commits.
#[test]
fn branches_with_two_common_commits_of_odd_signatures_can_be_merged() {
    let odd = "A B <a@b 1700000000 +0700";
    let fixture = new_fixture();
    fixture.commit_file("file", "first\n", "first");
    for name in ["one", "two"] {
        fixture.git(["switch", "--quiet", "--create", name, "main"]);
        fixture.commit_file("file", format!("{name}\n"), name);
        fixture.sign(odd, odd);
        fixture.git(["branch", &format!("common-{name}")]);
    }
    for (name, common) in [("one", "common-two"), ("two", "common-one")] {
        fixture.git(["switch", "--quiet", name]);
        fixture.git(["merge", "--quiet", "--no-edit", "--strategy=ours", common]);
        fixture.commit_file(name, "", "above it");
    }
    fixture.git(["config", "merge.conflictStyle", "diff3"]);
    let expected = fixture.try_git_in(fixture.path(), ["merge-tree", "two", "one"]);
    let expected = String::from_utf8(expected.stdout).expect("it is text");
    let (tree, _) = expected.split_once('\n').expect("a tree and its conflicts");
    let outcome = run(
        &fixture,
        "refs/heads/one",
        &Destination::Head,
        FastForward::Never,
    );
    let Ok(MergeOutcome::Conflicts(conflicts)) = outcome else {
        panic!("{outcome:?}");
    };
    checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default()).expect("accept them");
    let files = fixture.git(["cat-file", "blob", &format!("{tree}:file")]);
    let ours = String::from_utf8(fixture.read("file")).expect("it is text");
    let expected = files.replace("<<<<<<< two", "<<<<<<< HEAD");
    assert_eq!(ours.trim_end(), expected);
}

#[test]
fn nothing_can_be_merged_before_the_first_commit() {
    let fixture = diverged();
    fixture.git(["switch", "--quiet", "--orphan", "new"]);
    let outcome = into(&fixture, &Destination::Head);
    assert!(matches!(outcome, Err(ChangeError::NoCommitYet)));
}

#[test]
fn a_hook_can_refuse_or_change_the_message_and_another_one_runs_at_the_end() {
    let fixture = diverged();
    let before = state(&fixture, fixture.path());
    fixture.hook("commit-msg", "echo no; exit 1");
    let Err(ChangeError::Hook(failure)) = into(&fixture, &other()) else {
        panic!("the hook is ignored");
    };
    assert_eq!(failure.hook, HookName::CommitMsg);
    assert_eq!(state(&fixture, fixture.path()), before);
    fixture.hook("commit-msg", r#"echo "hook: $(cat "$1")" > "$1""#);
    fixture.hook("post-merge", r#"echo "$*"; git log -1 --format=%s; exit 1"#);
    fixture.git(["branch", "third", "main"]);
    let outcome = into(&fixture, &Destination::Branch(branch("third"))).unwrap();
    assert!(
        matches!(outcome, MergeOutcome::Merged(committed) if committed.hook == HookOutcome::Absent),
    );
    let Ok(MergeOutcome::Merged(committed)) = into(&fixture, &Destination::Head) else {
        panic!("not merged");
    };
    let failure = HookFailure {
        hook: HookName::PostMerge,
        output: "0\nhook: Merge branch 'theirs'\n".to_owned(),
    };
    assert_eq!(committed.hook, HookOutcome::Failed(failure));
}

#[test]
fn accepted_conflicts_look_as_after_a_merge_by_git() {
    let fixture = conflicting();
    let (ours, theirs) = (revision(&fixture, "main"), revision(&fixture, "theirs"));
    let conflicts = conflicts(&fixture, &Destination::Head);
    fixture.write("a", "mine");
    checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default()).unwrap();
    assert_eq!(fixture.git(["status", "--porcelain"]), " M a\nAA b\nA  c");
    assert_eq!(
        fixture.read("b"),
        b"<<<<<<< HEAD\n1\n=======\n2\n>>>>>>> theirs\n",
    );
    for (name, content) in [
        ("MERGE_HEAD", format!("{theirs}\n")),
        ("ORIG_HEAD", format!("{ours}\n")),
        ("MERGE_MODE", "no-ff".to_owned()),
        (
            "MERGE_MSG",
            "Merge branch 'theirs'\n\n# Conflicts:\n#\tb\n".to_owned(),
        ),
    ] {
        let path = format!(".git/{name}");
        assert_eq!(
            String::from_utf8(fixture.read(path)).unwrap(),
            content,
            "{name}",
        );
    }
    fixture.write("b", "3");
    fixture.git(["add", "b"]);
    fixture.git(["commit", "--quiet", "--cleanup=strip", "--no-edit"]);
    assert_eq!(
        show(&fixture, "HEAD"),
        format!("{ours} {theirs}|{WHO}|A U Thor|Merge branch 'theirs'"),
    );
}

#[test]
fn accepted_conflicts_of_another_branch_check_it_out() {
    let fixture = conflicting();
    fixture.hook("post-checkout", r#"echo "$*""#);
    let (from, to) = (revision(&fixture, "main"), revision(&fixture, "other"));
    let conflicts = conflicts(&fixture, &other());
    let hook = checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default()).unwrap();
    assert_eq!(
        hook,
        HookOutcome::Passed {
            output: format!("{from} {to} 1\n")
        },
    );
    assert_eq!(fixture.git(["branch", "--show-current"]), "other");
    assert_eq!(fixture.git(["status", "--porcelain"]), "AA b\nA  c");
    let entry = format!("{WHO}\tcheckout: moving from main to other");
    assert_eq!(log(&fixture, "HEAD").pop(), Some(entry));
    let message = String::from_utf8(fixture.read(".git/MERGE_MSG")).unwrap();
    assert!(message.starts_with("Merge branch 'theirs' into other\n"));
}

#[test]
fn local_changes_in_the_way_stop_accepted_conflicts() {
    for destination in [Destination::Head, other()] {
        let fixture = conflicting();
        let conflicts = conflicts(&fixture, &destination);
        fixture.write("b", "mine");
        let before = state(&fixture, fixture.path());
        let accept = || checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default());
        assert!(matches!(accept(), Err(ChangeError::Collisions(_))));
        fixture.git(["checkout", "--quiet", "b"]);
        fixture.write("a", "mine");
        fixture.git(["add", "a"]);
        let outcome = accept();
        assert!(matches!(outcome, Err(ChangeError::StagedChanges(paths)) if paths == ["a".into()]));
        fixture.git(["restore", "--staged", "a"]);
        fixture.git(["checkout", "--quiet", "a"]);
        fixture.write("b", "mine");
        assert_eq!(state(&fixture, fixture.path()), before);
        assert!(!fixture.join(".git/MERGE_HEAD").exists());
        assert!(!fixture.join(".git/MERGE_MSG").exists());
    }
}

#[test]
fn conflicts_of_a_branch_that_moved_cannot_be_accepted() {
    let fixture = conflicting();
    let conflicts = conflicts(&fixture, &Destination::Head);
    fixture.commit("another");
    let before = files(fixture.path());
    let outcome = checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default());
    assert!(matches!(outcome, Err(ChangeError::RefMoved(name)) if name == ref_name("HEAD")));
    assert_eq!(files(fixture.path()), before);
}

#[test]
fn one_merge_waits_for_the_other() {
    let fixture = conflicting();
    let conflicts = conflicts(&fixture, &Destination::Head);
    checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default()).unwrap();
    assert!(matches!(
        into(&fixture, &Destination::Head),
        Err(ChangeError::Unfinished(_))
    ));
    let again = checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default());
    assert!(matches!(again, Err(ChangeError::Unfinished(_))));
    assert!(matches!(
        into(&fixture, &other()),
        Ok(MergeOutcome::Conflicts(_))
    ));
}

/// The one file that cannot be written is the last but one of those that tell git
/// about the merge.
#[test]
fn conflicts_that_cannot_be_recorded_are_taken_back() {
    let fixture = conflicting();
    let conflicts = conflicts(&fixture, &Destination::Head);
    fixture.write(".git/ORIG_HEAD/file", "");
    let before = state(&fixture, fixture.path());
    checkout_conflicts(&open(&fixture), &conflicts, &Cancel::default()).unwrap_err();
    assert_eq!(state(&fixture, fixture.path()), before);
    for name in ["MERGE_MSG", "MERGE_MODE", "AUTO_MERGE", "MERGE_HEAD"] {
        assert!(!fixture.join(format!(".git/{name}")).exists(), "{name}");
    }
}

/// Each branch moves the submodule `s` to another commit, and adds a program `p` and a
/// link `l`.
#[test]
fn conflicts_know_submodules_programs_and_links() {
    let fixture = new_fixture();
    let commit_both = |digit: &str| {
        let submodule = format!("160000,{},s", digit.repeat(40));
        fixture.git(["update-index", "--add", "--cacheinfo", &submodule]);
        fixture.write("p", digit);
        fs::set_permissions(fixture.join("p"), Permissions::from_mode(0o755)).unwrap();
        fs::remove_file(fixture.join("l")).ok();
        symlink(digit, fixture.join("l")).unwrap();
        fixture.git(["add", "p", "l"]);
        fixture.git(["commit", "--quiet", "--message", digit]);
    };
    fixture.commit_file("a", "1", "first");
    fixture.git(["branch", "theirs"]);
    commit_both("1");
    fixture.git(["switch", "--quiet", "theirs"]);
    commit_both("2");
    fixture.git(["switch", "--quiet", "main"]);
    let files = conflicts(&fixture, &Destination::Head).files;
    let ours = files.iter().map(|file| file.ours.clone().unwrap());
    let described: Vec<_> = ours
        .map(|version| (version.path.to_string(), version.mode, version.source))
        .collect();
    let blob = |name| Source::Blob(revision(&fixture, name).object_id().into());
    let submodule = Source::Commit(commit_id(&"1".repeat(40)));
    let expected = [
        ("l".to_owned(), FileMode::Symlink, blob("main:l")),
        ("p".to_owned(), FileMode::Executable, blob("main:p")),
        ("s".to_owned(), FileMode::Submodule, submodule),
    ];
    assert_eq!(described, expected);
}
