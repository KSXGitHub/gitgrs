//! What the commit of a merge and the log say, here and with git.

use super::{diverged, run};
use crate::{
    CommitRequest, Destination, FastForward, MergeOutcome, MergeSource, checkout_conflicts, commit,
    initial_message, merge,
    testing::{copy, new_fixture, open, revision},
};
use bstr::{BString, ByteSlice};
use gitgrs_fixture::Fixture;
use gitgrs_git::RefName;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

/// Look at the merge on top, and take it back.
fn take_back(fixture: &Fixture) -> String {
    let text = fixture.git(["log", "-1", "--format=%B|%gs", "--walk-reflogs"]);
    fixture.git(["reset", "--quiet", "--hard", "HEAD~1"]);
    text
}

/// What the merge of a revision into `destination` by git says.
fn with_git(fixture: &Fixture, name: &str, destination: &str) -> String {
    fixture.git(["switch", "--quiet", destination]);
    fixture.git(["merge", "--quiet", "--no-ff", "--no-edit", name]);
    take_back(fixture)
}

/// Compare the merge of a branch, a tag and the like into what is checked out.
fn compare(fixture: &Fixture, name: &str, source: &str, destination: &str) {
    let expected = with_git(fixture, name, destination);
    run(fixture, source, &Destination::Head, FastForward::Never).unwrap();
    assert_eq!(take_back(fixture), expected, "{name} into {destination}");
}

#[test]
fn every_kind_of_source_is_named_as_git_names_it() {
    let fixture = diverged();
    fixture.git(["tag", "light", "theirs"]);
    let message = "--message=Subject\n\nBody\n";
    fixture.git(["tag", "--annotate", message, "annotated", "theirs"]);
    fixture.git(["update-ref", "refs/remotes/origin/r", "theirs"]);
    fixture.git(["update-ref", "refs/changes/1", "theirs"]);
    for (name, source) in [
        ("theirs", "refs/heads/theirs"),
        ("light", "refs/tags/light"),
        ("annotated", "refs/tags/annotated"),
        ("origin/r", "refs/remotes/origin/r"),
        ("refs/changes/1", "refs/changes/1"),
    ] {
        compare(&fixture, name, source, "other");
    }
    let id = revision(&fixture, "theirs");
    let expected = with_git(&fixture, &id.to_string(), "other");
    let cancel = Cancel::default();
    let (source, head) = (MergeSource::Commit(id), Destination::Head);
    merge(&open(&fixture), &source, &head, FastForward::Never, &cancel).unwrap();
    assert_eq!(take_back(&fixture), expected);
}

/// The configuration has patterns for branches that everything is merged into, and an
/// empty one takes back those before it.
#[test]
fn a_destination_is_named_unless_it_is_a_main_branch() {
    let fixture = diverged();
    fixture.git(["branch", "master", "main"]);
    for pattern in [None, Some("oth*"), Some(""), Some("m*")] {
        if let Some(pattern) = pattern {
            fixture.git(["config", "--add", "merge.suppressDest", pattern]);
        }
        for destination in ["main", "master", "other", "--detach"] {
            compare(&fixture, "theirs", "refs/heads/theirs", destination);
        }
    }
}

const THEIRS: &[u8] = b"refs/heads/th\xE9";

fn ours() -> [&'static OsStr; 2] {
    [OsStr::new("caf"), OsStr::from_bytes(b"caf\xE9")]
}

/// The text of the commit on top, and the last entry of the log of `HEAD`.
fn words(fixture: &Fixture) -> [BString; 2] {
    let commit = fixture.try_git_in(fixture.path(), ["cat-file", "commit", "HEAD"]);
    let (_, text) = commit.stdout.split_once_str("\n\n").unwrap();
    let log = fixture.read(".git/logs/HEAD");
    let (_, entry) = log.rsplit_once_str("\t").unwrap();
    [text.into(), entry.into()]
}

/// Merge `THEIRS`, and give git the same to do in a copy.
fn merge_both(fixture: &Fixture) -> (Fixture, MergeOutcome) {
    let reference = Fixture::empty_directory();
    copy(fixture, &reference);
    let arguments = ["merge", "--no-ff", "--no-edit"].map(OsStr::new);
    let theirs = OsStr::from_bytes(THEIRS.strip_prefix(b"refs/heads/").unwrap());
    let arguments = arguments.into_iter().chain([theirs]);
    reference.try_git_in(reference.path(), arguments);
    let source = MergeSource::Ref(RefName::new(THEIRS).unwrap());
    let (head, never) = (Destination::Head, FastForward::Never);
    let outcome = merge(&open(fixture), &source, &head, never, &Cancel::default()).unwrap();
    (reference, outcome)
}

#[test]
fn a_name_that_is_not_utf_8_is_written_as_git_writes_it() {
    for name in ours() {
        let fixture = diverged();
        let theirs = OsStr::from_bytes(THEIRS);
        fixture.git([OsStr::new("update-ref"), theirs, OsStr::new("theirs")]);
        let switch = ["switch", "--quiet", "--create"].map(OsStr::new);
        fixture.git(switch.into_iter().chain([name]));
        let (reference, outcome) = merge_both(&fixture);
        assert!(matches!(outcome, MergeOutcome::Merged(_)));
        // The commit has to be UTF-8, and the log has the bytes of the name.
        let [text, entry] = words(&fixture);
        assert!(text.contains_str("'thé'") && entry.contains_str(b"th\xE9:"));
        assert_eq!([text, entry], words(&reference));
    }
}

#[test]
fn a_name_keeps_its_bytes_in_a_commit_of_another_encoding() {
    let fixture = diverged();
    let theirs = OsStr::from_bytes(THEIRS);
    fixture.git([OsStr::new("update-ref"), theirs, OsStr::new("theirs")]);
    fixture.git(["config", "i18n.commitEncoding", "ISO-8859-1"]);
    let (reference, _) = merge_both(&fixture);
    let [text, entry] = words(&fixture);
    assert!(text.contains_str(b"'th\xE9'"));
    assert_eq!([text, entry], words(&reference));
    for fixture in [&fixture, &reference] {
        assert_eq!(fixture.git(["log", "-1", "--format=%e"]), "ISO-8859-1");
    }
}

#[test]
fn a_commit_that_ends_a_merge_has_such_a_name_too() {
    let fixture = new_fixture();
    let path = "line\nbreak";
    fixture.commit_file(path, "1", "first");
    fixture.git(["switch", "--quiet", "--create", "theirs"]);
    fixture.commit_file(path, "2", "second");
    let theirs = OsStr::from_bytes(THEIRS);
    fixture.git([OsStr::new("update-ref"), theirs, OsStr::new("theirs")]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file(path, "3", "third");

    let (reference, outcome) = merge_both(&fixture);
    let MergeOutcome::Conflicts(conflicts) = outcome else {
        panic!("no conflict");
    };
    let (repository, cancel) = (open(&fixture), Cancel::default());
    checkout_conflicts(&repository, &conflicts, &cancel).unwrap();
    let message = |fixture: &Fixture| BString::from(fixture.read(".git/MERGE_MSG"));
    assert_eq!(message(&fixture), message(&reference));

    for fixture in [&fixture, &reference] {
        fixture.git(["add", "--all"]);
    }
    let proposed = initial_message(&repository, None, &cancel).unwrap();
    let request = CommitRequest {
        message: format!("{}\nMore\n", proposed.text),
        ..CommitRequest::default()
    };
    commit(&repository, &request, &cancel).unwrap();
    let [text, entry] = words(&fixture);
    assert_eq!(text, "Merge branch 'thé'\n\nMore\n");
    assert_eq!(entry, "commit (merge): Merge branch 'thé'\n");
}
