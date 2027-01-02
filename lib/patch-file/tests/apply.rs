//! What `git am` makes of the files.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    reason = "a test fails by panicking"
)]

use gitgrs_diff::Text;
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use gitgrs_patch_file::{PatchFileError, write_change, write_patch};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, os::unix::fs::PermissionsExt};

fn patch(fixture: &Fixture, context: u32) -> Vec<u8> {
    let repository = Repository::open(fixture.path()).unwrap();
    let head = repository.resolve("HEAD".into()).unwrap();
    let commit = repository.commit(head).unwrap();
    let mut output = Vec::new();
    write_patch(
        &mut output,
        &repository,
        &commit,
        context,
        &Cancel::default(),
    )
    .unwrap();
    output
}

/// Apply the last commit to its parent with git, and compare the two.
fn check_round_trip(fixture: &Fixture) {
    for context in [0, 3] {
        let original = fixture.git(["rev-parse", "HEAD"]);
        let patch = patch(fixture, context);
        let file = tempfile::NamedTempFile::new().unwrap();
        fs::write(file.path(), &patch).unwrap();
        fixture.git(["checkout", "-q", "--detach", "HEAD~"]);
        let file = file.path().to_str().unwrap();
        // Otherwise git takes the carriage returns for those of a mail.
        fixture.git(["am", "--keep-cr", file]);
        let described = |revision: &str| {
            fixture.git(["show", "-s", "--format=%T%n%an <%ae>%n%ad%n%B", revision])
        };
        assert_eq!(described("HEAD"), described(original.trim()));
        fixture.git(["checkout", "-q", "--detach", original.trim()]);
    }
}

#[test]
fn changes_of_every_kind_survive() {
    let fixture = Fixture::new();
    fixture.write(
        "changed",
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n",
    );
    fixture.write("deleted", "gone\n");
    fixture.write("dir with space/moved from", "the same\nin both\nplaces\n");
    fixture.write("script", "#!/bin/sh\n");
    fixture.write("turned", "into a link\n");
    fixture.write("picture", b"\0\x01\x02");
    fixture.write("binary that goes", b"\0gone");
    fixture.write("open end", "no newline");
    fixture.commit("Begin");
    fixture.write(
        "changed",
        "one\n2\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n",
    );
    fs::remove_file(fixture.join("deleted")).unwrap();
    fs::remove_file(fixture.join("binary that goes")).unwrap();
    fixture.git(["mv", "dir with space/moved from", r#"moved "to""#]);
    fs::set_permissions(fixture.join("script"), PermissionsExt::from_mode(0o755)).unwrap();
    fs::remove_file(fixture.join("turned")).unwrap();
    std::os::unix::fs::symlink("changed", fixture.join("turned")).unwrap();
    let noise: Vec<u8> = (0..5000_u32).map(|at| (at * at % 251) as u8).collect();
    fixture.write("picture", &noise);
    fixture.write("new\tpicture", &noise);
    fixture.write("open end", "no newline here");
    fixture.write("empty", "");
    fixture.write("tiếng Việt.txt", "xin chào\r\n");
    fixture.commit("Change everything");
    check_round_trip(&fixture);
}

#[test]
fn who_and_why_survive() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1\n", "Begin");
    fixture.write("file", "2\n");
    fixture.git(["add", "."]);
    let message = "Sửa lỗi: một dòng rất dài để nó phải được chia thành nhiều phần\n\nThe body, có dấu.\n\n- and a list\n";
    let author = "--author=Khải K. Hoàng <khai@example.com>";
    let date = "--date=2021-02-03T04:05:06-0330";
    fixture.git(["commit", "-q", author, date, "-m", message]);
    check_round_trip(&fixture);
}

#[test]
fn a_subject_of_two_lines_becomes_one() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1\n", "Begin");
    fixture.commit_file("file", "2\n", "one\ntwo\n\nbody");
    let patch = String::from_utf8(patch(&fixture, 3)).unwrap();
    assert!(
        patch.contains("\nSubject: [PATCH] one two\n\nbody\n\n---\n"),
        "{patch}",
    );
}

#[test]
fn a_first_commit_adds_every_file() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1\n", "Begin");
    let text = String::from_utf8(patch(&fixture, 3)).unwrap();
    assert!(text.contains("\nSubject: [PATCH] Begin\n"), "{text}");
    assert!(text.contains("\nnew file mode 100644\n"), "{text}");
    assert!(text.contains("\n@@ -0,0 +1 @@\n+1\n-- \n"), "{text}");
    assert!(text.contains("\n--- /dev/null\n+++ b/file\n"), "{text}");
    // A mode after the ids would be that of both files.
    let (nothing, file) = ("0".repeat(40), fixture.git(["rev-parse", ":file"]));
    let index = format!("\nindex {nothing}..{file}\n");
    assert!(text.contains(&index), "{text}");
}

#[test]
fn the_summary_names_every_file_and_counts_its_lines() {
    let fixture = Fixture::new();
    fixture.write("edited", "1\n2\n");
    fixture.write("old", "the same\n");
    fixture.commit("Begin");
    fixture.write("edited", "1\n3\n4\n");
    fixture.git(["mv", "old", "new"]);
    fixture.commit("Change");
    let text = String::from_utf8(patch(&fixture, 3)).unwrap();
    let (_, summary) = text.split_once("\n---\n").unwrap();
    let (summary, _) = summary.split_once("\n\n").unwrap();
    assert_eq!(
        summary,
        " edited     | 3 ++-\n old => new | 0 \n 2 files changed, 2 insertions(+), 1 deletion(-)",
    );
}

#[test]
fn the_ids_are_followed_by_the_mode_if_it_is_still_the_same() {
    let fixture = Fixture::new();
    fixture.write("edited", "1\n");
    fixture.write("script", "1\n");
    fixture.commit("Begin");
    fixture.write("edited", "2\n");
    fixture.write("script", "3\n");
    fs::set_permissions(fixture.join("script"), PermissionsExt::from_mode(0o755)).unwrap();
    fixture.commit("Change");
    let text = String::from_utf8(patch(&fixture, 3)).unwrap();
    for (name, mode) in [("edited", " 100644"), ("script", "")] {
        let id = |commit| fixture.git(["rev-parse", &format!("{commit}:{name}")]);
        let index = format!("\nindex {}..{}{mode}\n", id("HEAD~"), id("HEAD"));
        assert!(text.contains(&index), "{index}{text}");
    }
}

#[test]
fn a_file_that_is_text_on_one_side_only_is_written_as_binary() {
    for (old, new) in [("text\n", "\0"), ("\0", "text\n")] {
        let fixture = Fixture::new();
        fixture.commit_file("file", old, "Begin");
        fixture.commit_file("file", new, "Change");
        let text = String::from_utf8(patch(&fixture, 3)).unwrap();
        assert!(text.contains("\nGIT binary patch\n"), "{text}");
        check_round_trip(&fixture);
    }
}

#[test]
fn a_cancelled_job_says_so() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1\n", "Begin");
    let repository = Repository::open(fixture.path()).unwrap();
    let commit = repository.resolve("HEAD".into()).unwrap();
    let commit = repository.commit(commit).unwrap();
    let cancel = Cancel::default();
    cancel.cancel();
    let result = write_patch(&mut Vec::new(), &repository, &commit, 3, &cancel);
    assert!(matches!(result, Err(PatchFileError::Repository(_))));
}

/// The texts are not those of the repository, as with a part of a change.
#[test]
fn a_change_to_any_text_applies() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1\n2\n3\n", "Begin");
    fixture.commit_file("file", "1\n2 and more\n3 and more\n", "Change");
    let repository = Repository::open(fixture.path()).unwrap();
    let commit = |name: &str| {
        let id = repository.resolve(name.into()).unwrap();
        repository.commit(id).unwrap()
    };
    let (old, new) = (commit("HEAD~").tree, commit("HEAD").tree);
    let changes = repository.tree_changes(old, new, &Cancel::default());
    let text = |text: &str| Text::try_from(text.as_bytes().to_owned()).unwrap();
    let (old, new) = (text("1\n2\n3\n"), text("1\n2 and more\n3\n"));
    let write = |texts| {
        let mut patch = Vec::new();
        write_change(&mut patch, &changes.as_ref().unwrap()[0], texts, 3).unwrap();
        patch
    };
    fixture.git(["checkout", "-q", "--detach", "HEAD~"]);
    fixture.write("patch", write((&old, &new)));
    fixture.git(["apply", "patch"]);
    assert_eq!(fs::read(fixture.join("file")).unwrap(), new.bytes());
    let unchanged = String::from_utf8(write((&old, &old))).unwrap();
    assert!(
        unchanged.starts_with("diff --git a/file b/file\n"),
        "{unchanged}",
    );
    assert!(!unchanged.contains("---"), "{unchanged}");
}

#[test]
fn the_oldest_commit_of_a_shallow_clone_adds_every_file() {
    let source = Fixture::new();
    source.commit_file("old", "1\n", "Begin");
    source.commit_file("new", "1\n", "Go on");
    let clone = Fixture::empty_directory();
    let address = format!("file://{}", source.path().display());
    clone.git(["clone", "--quiet", "--depth=1", &address, "."]);
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), patch(&clone, 3)).unwrap();
    let empty = Fixture::new();
    empty.git(["am", file.path().to_str().unwrap()]);
    let tree = |fixture: &Fixture| fixture.git(["rev-parse", "HEAD^{tree}"]);
    assert_eq!(tree(&empty), tree(&source));
}

/// Other tools have written commits whose signature is none for git.
#[test]
fn the_parent_needs_no_signature() {
    let fixture = Fixture::new();
    fixture.commit_file("one", "1\n", "Begin");
    let tree = fixture.git(["rev-parse", "HEAD^{tree}"]);
    fixture.write("raw", format!("tree {tree}\nauthor nobody\n\nBegin\n"));
    let odd = fixture.git(["hash-object", "-t", "commit", "-w", "--literally", "raw"]);
    fixture.git(["reset", "--quiet", "--soft", &odd]);
    fixture.commit_file("one", "2\n", "Go on");
    let patch = String::from_utf8(patch(&fixture, 3)).unwrap();
    assert!(patch.contains("\n-1\n+2\n"), "{patch}");
}
