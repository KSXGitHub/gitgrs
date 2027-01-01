use crate::{
    ChangeKind, CommitId, FileChange, FileMode, GitError, RepoPath, Repository, Source, TreeEntry,
    TreeId,
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, os::unix::fs::symlink, str::FromStr};

fn open(fixture: &Fixture) -> Repository {
    Repository::open(fixture.path()).expect("open the repository")
}

fn tree(fixture: &Fixture, revision: &str) -> TreeId {
    let tree = fixture.git(["rev-parse", &format!("{revision}^{{tree}}")]);
    gix::ObjectId::from_str(&tree).expect("an id").into()
}

fn commit_all(fixture: &Fixture) -> TreeId {
    fixture.git(["add", "--all"]);
    fixture.commit("all");
    tree(fixture, "HEAD")
}

fn changes(fixture: &Fixture, old: TreeId, new: TreeId) -> Vec<FileChange> {
    let changes = open(fixture).tree_changes(old, new, &Cancel::default());
    changes.expect("compare the trees")
}

fn summary(changes: &[FileChange]) -> Vec<(ChangeKind, String)> {
    let path = |change: &FileChange| change.path().expect("it has one").to_string();
    changes
        .iter()
        .map(|change| (change.kind(), path(change)))
        .collect()
}

#[test]
fn a_directory_lists_what_is_directly_in_it() {
    let fixture = Fixture::new();
    let sub = CommitId::from(gix::ObjectId::from_str(&fixture.commit("first")).expect("an id"));
    fixture.write("dir/iné/deep", "1");
    fixture.write("dir/file", "2");
    symlink("dir", fixture.join("link")).expect("make a link");
    fixture.git(["add", "--all"]);
    let entry = format!("160000,{sub},module");
    fixture.git(["update-index", "--add", "--chmod=+x", "dir/file"]);
    fixture.git(["update-index", "--add", "--cacheinfo", &entry]);
    fixture.git(["commit", "--quiet", "--message", "second"]);
    let repository = open(&fixture);
    let list = |tree, path: &str| repository.directory(tree, &path.into()).expect("list it");
    let root = list(tree(&fixture, "HEAD"), "");
    let [
        TreeEntry::Directory { path, tree },
        TreeEntry::File(link),
        TreeEntry::File(module),
    ] = root.as_slice()
    else {
        panic!("unexpected entries: {root:?}");
    };
    assert_eq!(*path, RepoPath::from("dir"));
    assert_eq!((&link.path, link.mode), (&"link".into(), FileMode::Symlink));
    assert_eq!(
        (module.mode, module.source),
        (FileMode::Submodule, Source::Commit(sub)),
    );
    let inner = list(*tree, "dir");
    let paths: Vec<_> = inner
        .iter()
        .map(TreeEntry::path)
        .map(ToString::to_string)
        .collect();
    assert_eq!(paths, ["dir/file", "dir/iné"]);
    assert!(matches!(&inner[0], TreeEntry::File(file) if file.mode == FileMode::Executable));
}

#[test]
fn files_are_listed_by_path_and_directories_are_not() {
    let fixture = Fixture::new();
    fixture.write("b/gone", "1");
    fixture.write("same", "same");
    fixture.write("edited", "2");
    let old = commit_all(&fixture);
    fs::remove_file(fixture.join("b/gone")).expect("remove the file");
    fixture.write("edited", "3");
    fixture.write("a/b/new", "4");
    let new = commit_all(&fixture);
    let expected = [
        (ChangeKind::Added, "a/b/new".to_owned()),
        (ChangeKind::Deleted, "b/gone".to_owned()),
        (ChangeKind::Modified, "edited".to_owned()),
    ];
    assert_eq!(summary(&changes(&fixture, old, new)), expected);
    assert_eq!(changes(&fixture, new, new), []);
    let all = changes(&fixture, open(&fixture).empty_tree(), old);
    assert_eq!(all.len(), 3);
}

/// The name that sorts first is that of the old file, but the new one counts.
#[test]
fn a_renamed_file_is_recognised_by_its_content() {
    let fixture = Fixture::new();
    let content: String = (0..50).map(|line| format!("line {line}\n")).collect();
    fixture.write("a", &content);
    fixture.write("b", "x");
    let old = commit_all(&fixture);
    fixture.git(["mv", "a", "c"]);
    fixture.write("c", content.replace("line 7\n", "seven\n"));
    fixture.write("b", "y");
    let new = commit_all(&fixture);
    let found = changes(&fixture, old, new);
    let expected = [
        (ChangeKind::Modified, "b".to_owned()),
        (ChangeKind::Renamed, "c".to_owned()),
    ];
    assert_eq!(summary(&found), expected);
    assert_eq!(found[1].renamed_from(), Some(&"a".into()));
    assert!(!found[1].is_copy);
    fixture.git(["config", "diff.renames", "false"]);
    assert_eq!(changes(&fixture, old, new).len(), 3);
}

#[test]
fn a_cancelled_comparison_says_so() {
    let fixture = Fixture::new();
    fixture.write("a", "1");
    let new = commit_all(&fixture);
    let cancel = Cancel::default();
    cancel.cancel();
    let repository = open(&fixture);
    let result = repository.tree_changes(repository.empty_tree(), new, &cancel);
    assert!(matches!(result, Err(GitError::Cancelled)));
}
