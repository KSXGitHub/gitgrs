use crate::{
    Content, FileChange, FileMode, FileVersion, GitError, Repository, Source, looks_binary,
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, os::unix::fs::symlink};

fn open(fixture: &Fixture) -> Repository {
    Repository::open(fixture.path()).expect("open the repository")
}

/// The change of the one file that differs from the index.
fn unstaged(fixture: &Fixture) -> FileChange {
    let status = open(fixture)
        .status(&Cancel::default())
        .expect("read the status");
    let [change] = status.unstaged.try_into().expect("one file changed");
    change
}

fn read(fixture: &Fixture, change: &FileChange) -> (Content, Content) {
    let mut reader = open(fixture).content_reader().expect("make a reader");
    reader.read(change).expect("read the contents")
}

fn text(content: &str) -> Content {
    Content::Text(content.as_bytes().to_vec())
}

fn in_work_dir(path: &str, mode: FileMode) -> FileChange {
    let version = FileVersion {
        path: path.into(),
        mode,
        source: Source::WorkDir,
    };
    FileChange {
        new: Some(version),
        ..FileChange::default()
    }
}

#[test]
fn both_sides_are_read() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "old\n", "first");
    fixture.write("file", "new\n");
    let change = unstaged(&fixture);
    assert_eq!(read(&fixture, &change), (text("old\n"), text("new\n")));
    fs::remove_file(fixture.join("file")).expect("remove the file");
    assert_eq!(
        read(&fixture, &unstaged(&fixture)),
        (text("old\n"), Content::Missing),
    );
}

/// What a commit holds is not what the working directory holds now.
#[test]
fn a_commit_is_read_without_the_working_directory() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "old\n", "first");
    let first = open(&fixture).resolve("HEAD".into()).expect("a commit");
    fixture.commit_file("file", "new\n", "second");
    fixture.write("file", "later\n");
    let repository = open(&fixture);
    let second = repository.resolve("HEAD".into()).expect("a commit");
    let tree = |commit| repository.commit(commit).expect("read the commit").tree;
    let changes = repository.tree_changes(tree(first), tree(second), &Cancel::default());
    let [change] = changes.expect("compare").try_into().expect("one change");
    assert_eq!(read(&fixture, &change), (text("old\n"), text("new\n")));
    fs::remove_file(fixture.join("file")).expect("remove the file");
    assert_eq!(read(&fixture, &change), (text("old\n"), text("new\n")));
}

/// The line endings in the working directory are not a change.
#[test]
fn a_file_is_read_as_it_would_be_staged() {
    let fixture = Fixture::new();
    fixture.git(["config", "core.autocrlf", "true"]);
    fixture.commit_file("file", "1\n2\n", "first");
    fixture.write("file", "1\r\n3\r\n");
    let change = unstaged(&fixture);
    assert_eq!(read(&fixture, &change), (text("1\n2\n"), text("1\n3\n")));
    let new = change.new.expect("it is there");
    let raw = open(&fixture).raw_content(&new).expect("read the file");
    assert_eq!(raw, b"1\r\n3\r\n");
}

/// The reader is the same, so the second file must not get what the first had.
#[test]
fn one_reader_reads_many_files() {
    let fixture = Fixture::new();
    fixture.write("a", "1");
    fixture.write("b", "2");
    let mut reader = open(&fixture).content_reader().expect("make a reader");
    let mut read = |path| {
        let change = in_work_dir(path, FileMode::Regular);
        reader.read(&change).expect("read the contents")
    };
    assert_eq!(read("a"), (Content::Missing, text("1")));
    assert_eq!(read("b"), (Content::Missing, text("2")));
    fixture.write("a", "3");
    assert_eq!(read("a"), (Content::Missing, text("3")));
}

#[test]
fn a_binary_file_is_not_text() {
    let fixture = Fixture::new();
    fixture.write(".gitattributes", "*.lock binary\n");
    fixture.write("data", b"a\0b");
    fixture.write("x.lock", "text");
    let new = |path| read(&fixture, &in_work_dir(path, FileMode::Regular)).1;
    assert_eq!(new("data"), Content::Binary { size: 3 });
    assert_eq!(new("x.lock"), Content::Binary { size: 4 });
}

#[test]
fn a_file_over_the_threshold_of_git_is_too_large() {
    let fixture = Fixture::new();
    fixture.git(["config", "core.bigFileThreshold", "10"]);
    fixture.write("small", "0123456789");
    fixture.write("binary", "012345678\0");
    fixture.write("large", "0123456789\n");
    let new = |path| read(&fixture, &in_work_dir(path, FileMode::Regular)).1;
    assert_eq!(new("small"), text("0123456789"));
    assert_eq!(new("binary"), Content::Binary { size: 10 });
    assert_eq!(new("large"), Content::TooLarge { size: 11 });
}

#[test]
fn a_configured_program_makes_text_of_a_binary_file() {
    let fixture = Fixture::new();
    fixture.write(".gitattributes", "*.up diff=upper\n");
    fixture.git(["config", "diff.upper.textconv", "tr a-z A-Z <"]);
    fixture.commit_file("x.up", "old\n", "first");
    fixture.write("x.up", "new\n");
    let converted = |content: &str| Content::Converted(content.as_bytes().to_vec());
    let expected = (converted("OLD\n"), converted("NEW\n"));
    assert_eq!(read(&fixture, &unstaged(&fixture)), expected);
}

#[test]
fn the_content_of_a_link_is_its_target() {
    let fixture = Fixture::new();
    fixture.write("target", "not this");
    symlink("target", fixture.join("link")).expect("make a link");
    let change = in_work_dir("link", FileMode::Symlink);
    assert_eq!(read(&fixture, &change).1, text("target"));
    let version = change.new.expect("it is there");
    assert_eq!(
        open(&fixture).raw_content(&version).expect("read the link"),
        b"target",
    );
}

#[test]
fn a_submodule_is_compared_by_its_commit() {
    let fixture = Fixture::new();
    let commit = fixture.commit("first");
    let id = open(&fixture)
        .resolve("HEAD".into())
        .expect("there is a commit");
    let version = FileVersion {
        path: "module".into(),
        mode: FileMode::Submodule,
        source: Source::Commit(id),
    };
    let expected = format!("Subproject commit {commit}\n");
    let raw = open(&fixture).raw_content(&version).expect("make the text");
    assert_eq!(raw, expected.as_bytes());
    let change = FileChange {
        old: Some(version),
        ..FileChange::default()
    };
    assert_eq!(read(&fixture, &change), (text(&expected), Content::Missing));
}

#[test]
fn only_the_start_of_a_file_tells_whether_it_is_binary() {
    let mut bytes = vec![b'a'; 8001];
    bytes[8000] = 0;
    assert!(!looks_binary(&bytes));
    bytes[7999] = 0;
    assert!(looks_binary(&bytes));
    assert!(!looks_binary(b""));
}

#[test]
fn the_size_is_that_of_the_raw_content() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "old\n", "first");
    fixture.write("file", "newer\n");
    let repository = open(&fixture);
    let FileChange { old, new, .. } = unstaged(&fixture);
    for (version, expected) in [(old, 4), (new, 6_u8)] {
        let version = version.expect("both are there");
        let size = repository.raw_size(&version).expect("find the size");
        let content = repository.raw_content(&version).expect("read the file");
        assert_eq!((size, content.len()), (expected.into(), expected.into()));
    }
    fs::remove_file(fixture.join("file")).expect("remove the file");
    let gone = in_work_dir("file", FileMode::Regular)
        .new
        .expect("it was set");
    assert!(repository.raw_size(&gone).is_err());
}

#[test]
fn a_file_that_cannot_be_read_is_named() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let change = in_work_dir("file", FileMode::Symlink);
    let result = open(&fixture).content_reader().unwrap().read(&change);
    let text = result.expect_err("it is no link").to_string();
    let path = fixture.join("file").display().to_string();
    assert_eq!(text, format!("{path}: Invalid argument (os error 22)"));
}

/// A reader that opened it would wait for a program that writes to it.
#[test]
fn a_pipe_in_the_place_of_a_file_is_an_error() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "old\n", "first");
    fs::remove_file(fixture.join("file")).expect("remove the file");
    fixture.make_pipe("file");
    let change = unstaged(&fixture);
    let repository = open(&fixture);
    let mut reader = repository.content_reader().expect("make a reader");
    let version = change.new.as_ref().expect("the pipe");
    for error in [
        reader.read(&change).map(drop),
        repository.raw_content(version).map(drop),
    ] {
        let Err(GitError::Irregular(path)) = error else {
            panic!("{error:?}");
        };
        assert_eq!(path, fixture.join("file"));
    }
}

/// The scan knew another file, which has made way for a link since.
#[test]
fn a_link_is_not_followed_where_a_file_is_expected() {
    let fixture = Fixture::new();
    fixture.write("secret", "secret");
    symlink("secret", fixture.join("file")).expect("make a link");
    let change = in_work_dir("file", FileMode::Regular);
    let result = open(&fixture)
        .content_reader()
        .expect("make a reader")
        .read(&change);
    assert!(matches!(result, Err(GitError::Irregular(_))), "{result:?}");
}

/// Git warns about such a file, and refuses only to add it.
#[test]
fn a_file_whose_line_endings_would_change_can_be_looked_at() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1\n", "first");
    for (key, value) in [("core.autocrlf", "true"), ("core.safecrlf", "true")] {
        fixture.git(["config", key, value]);
    }
    fixture.write("file", "1\n2\n");
    let change = unstaged(&fixture);
    assert_eq!(read(&fixture, &change), (text("1\n"), text("1\n2\n")));
}

#[test]
fn an_attribute_says_that_a_file_is_a_text() {
    let fixture = Fixture::new();
    fixture.git(["config", "diff.known.binary", "false"]);
    fixture.write(".gitattributes", "set diff\nnamed diff=known\n");
    for name in ["set", "named", "plain"] {
        fixture.write(name, "\0old\n");
    }
    fixture.commit("first");
    for (name, is_text) in [("set", true), ("named", true), ("plain", false)] {
        fixture.write(name, "\0new\n");
        let expected = match is_text {
            true => (text("\0old\n"), text("\0new\n")),
            false => (Content::Binary { size: 5 }, Content::Binary { size: 5 }),
        };
        assert_eq!(read(&fixture, &unstaged(&fixture)), expected, "{name}");
        fixture.git(["restore", name]);
    }
}
