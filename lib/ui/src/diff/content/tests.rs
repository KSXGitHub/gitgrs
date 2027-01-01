use super::{Comparison, DiffOptions, Extent, measure, read};
use gitgrs_diff::{LineStat, Whitespace};
use gitgrs_fixture::Fixture;
use gitgrs_git::{FileChange, Repository};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// What the last commit changed.
fn changes(fixture: &Fixture) -> (Repository, Vec<FileChange>) {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let tree = |revision: &str| {
        let id = repository.resolve(revision.into()).expect("resolve it");
        repository.commit(id).expect("read the commit").tree
    };
    let changes = repository.tree_changes(tree("HEAD~1"), tree("HEAD"), &Cancel::default());
    let changes = changes.expect("compare the trees");
    (repository, changes)
}

/// Say what there is to see about each file of the last commit.
fn outline(fixture: &Fixture, options: DiffOptions) -> Vec<String> {
    let (repository, changes) = changes(fixture);
    let mut reader = repository.content_reader().expect("read contents");
    let describe = |change: &FileChange| match read(&mut reader, change, options) {
        Ok(Comparison::Text(diff)) => format!("{} changes", diff.blocks.len()),
        Ok(Comparison::Picture) => "a picture".to_owned(),
        Ok(Comparison::Notice(notice)) => notice,
        Err(error) => error.to_string(),
    };
    changes.iter().map(describe).collect()
}

#[test]
fn a_file_without_lines_says_why() {
    let fixture = Fixture::new();
    fixture.write("binary", "\0\0");
    fixture.write("gone", "");
    fixture.write("moved", "the same\nlines\nas before\n");
    fixture.write("script", "run\n");
    fixture.commit("Begin");
    fixture.write("binary", "\0\0\0");
    fixture.write("new", "");
    fixture.git(["rm", "--quiet", "gone"]);
    fixture.git(["mv", "moved", "to"]);
    fixture.git(["add", "script"]);
    fixture.git(["update-index", "--chmod=+x", "script"]);
    fixture.git(["add", "new", "binary"]);
    fixture.git(["commit", "--quiet", "--message", "Change"]);
    let mut outline = outline(&fixture, DiffOptions::default());
    outline.sort();
    let expected = [
        "An empty file was added",
        "An empty file was deleted",
        "Binary file",
        "The content is the same as before",
        "The mode changed from 100644 to 100755",
    ];
    assert_eq!(outline, expected);
}

#[test]
fn whitespace_can_be_left_out_of_account() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "one two\n", "Begin");
    fixture.commit_file("file", "one   two\n", "Change");
    assert_eq!(outline(&fixture, DiffOptions::default()), ["1 changes"]);
    let ignoring = DiffOptions {
        whitespace: Whitespace::Ignore,
        ..DiffOptions::default()
    };
    assert_eq!(outline(&fixture, ignoring), ["Only whitespace changed"]);
}

#[test]
fn lines_are_counted_on_both_sides() {
    let fixture = Fixture::new();
    fixture.write("file", "one\ntwo\nthree\n");
    fixture.write("binary", "\0");
    fixture.commit("Begin");
    fixture.write("file", "one\n2\n");
    fixture.write("binary", "\0\0");
    fixture.commit("Change");
    let (repository, changes) = changes(&fixture);
    let mut reader = repository.content_reader().expect("read contents");
    let mut extent = |change| measure(&mut reader, change, Whitespace::default());
    let extents: Vec<_> = changes
        .iter()
        .map(|change| extent(change).expect("read the file"))
        .collect();
    let stat = LineStat {
        added: 1,
        removed: 2,
    };
    assert_eq!(extents, [Extent::Binary, Extent::Lines(stat)]);
}
