use super::{Comparison, DiffOptions, Extent, MOST_BYTES, MOST_LINES, measure, read};
use gitgrs_diff::{LineStat, Whitespace};
use gitgrs_fixture::Fixture;
use gitgrs_git::{FileChange, Repository};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

const THREE_LINES: DiffOptions = DiffOptions {
    context: Some(3),
    whitespace: Whitespace::Compare,
};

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

/// How much of the only file of the last commit has changed.
fn extent(fixture: &Fixture) -> Extent {
    let (repository, changes) = changes(fixture);
    let mut reader = repository.content_reader().expect("read contents");
    let extent = measure(&mut reader, &changes[0], Whitespace::Compare);
    extent.expect("read the file")
}

/// Say what there is to see about each file of the last commit.
fn outline(fixture: &Fixture, options: DiffOptions) -> Vec<String> {
    let (repository, changes) = changes(fixture);
    let mut reader = repository.content_reader().expect("read contents");
    let describe = |change: &FileChange| match read(&mut reader, change, options, false) {
        Ok(Comparison::Text(diff)) => format!("{} changes", diff.blocks.len()),
        Ok(Comparison::Picture) => "a picture".to_owned(),
        Ok(Comparison::Large(text)) => format!("large: {text}"),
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
        "Binary file, 2 -> 3 bytes",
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

#[test]
fn a_pdf_is_binary_even_if_it_looks_like_text() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    fixture.commit_file("manual", "%PDF-1.7\ntext\n", "Add a manual");
    let expected = "Binary file, 14 bytes, added";
    assert_eq!(outline(&fixture, DiffOptions::default()), [expected]);
    assert_eq!(extent(&fixture), Extent::Binary);
}

#[test]
fn a_binary_file_says_how_large_it_was_and_is() {
    let fixture = Fixture::new();
    fixture.write("altered", "\0one");
    fixture.write("gone", "\0gone");
    fixture.write("grown", "\0");
    fixture.write("moved", "\0moved");
    fixture.write("program", "\0program");
    fixture.write("text", "one\n");
    fixture.commit("Begin");
    fixture.write("altered", "\0two");
    fixture.write("grown", "\0".repeat(5000));
    fixture.write("new", "\0new");
    fixture.write("text", "\0");
    fixture.git(["rm", "--quiet", "gone"]);
    fixture.git(["mv", "moved", "to"]);
    fixture.git(["add", "altered", "grown", "new", "text"]);
    fixture.git(["update-index", "--chmod=+x", "program"]);
    fixture.git(["commit", "--quiet", "--message", "Change"]);
    let mut outline = outline(&fixture, DiffOptions::default());
    outline.sort();
    let expected = [
        "Binary file, 1 -> 5000 bytes",
        "Binary file, 4 -> 1 bytes",
        "Binary file, 4 bytes before and after",
        "Binary file, 4 bytes, added",
        "Binary file, 5 bytes, deleted",
        "The content is the same as before",
        "The mode changed from 100644 to 100755",
    ];
    assert_eq!(outline, expected);
}

/// The size of what the program has written is not that of the file.
#[test]
fn a_binary_file_that_only_one_side_converts_has_no_size() {
    let fixture = Fixture::new();
    fixture.git(["config", "diff.words.textconv", "echo words #"]);
    fixture.write(".gitattributes", "*.words diff=words\n");
    let words = "\0words\n".repeat(50);
    fixture.commit_file("file.words", &words, "Begin");
    fixture.git(["mv", "file.words", "file.bin"]);
    fixture.write("file.bin", format!("{words}!"));
    fixture.commit("Move");
    assert_eq!(outline(&fixture, DiffOptions::default()), ["Binary file"]);
}

#[test]
fn a_file_that_git_does_not_look_at_is_called_too_large() {
    let fixture = Fixture::new();
    fixture.git(["config", "core.bigFileThreshold", "1m"]);
    fixture.commit("Begin");
    fixture.commit_file("large", "text\n".repeat(700_000), "Add a large file");
    let expected = "The file is too large to be compared: 3 MB";
    assert_eq!(outline(&fixture, DiffOptions::default()), [expected]);
    assert_eq!(extent(&fixture), Extent::Large);
}

/// The lines are only compared, or handed over, once the user asks for it.
#[test]
fn a_file_with_very_much_to_show_waits() {
    let most = MOST_LINES as usize;
    let bytes = "line\n".len();
    for (lines, old, expected) in [
        (most, 0, None),
        (most + 1, 0, Some("10001 lines differ.")),
        // All but one of these are as they were.
        (MOST_BYTES / 2 / bytes, MOST_BYTES / 2 / bytes - 1, None),
        (
            MOST_BYTES / 2 / bytes + 2,
            MOST_BYTES / 2 / bytes + 1,
            Some("Both versions together have 32 MB."),
        ),
    ] {
        let fixture = Fixture::new();
        fixture.commit_file("file", "line\n".repeat(old), "Begin");
        fixture.commit_file("file", "line\n".repeat(lines), "Change it");
        let (repository, changes) = changes(&fixture);
        let mut reader = repository.content_reader().expect("read contents");
        let options = DiffOptions::default();
        let mut read = |is_wanted| {
            let read = read(&mut reader, &changes[0], options, is_wanted);
            match read.expect("read the file") {
                Comparison::Large(text) => Some(text),
                Comparison::Text(_) => None,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(read(false).as_deref(), expected);
        assert_eq!(read(true), None);
        let is_large = extent(&fixture) == Extent::Large;
        assert_eq!(is_large, expected.is_some_and(|text| text.contains("MB")));
    }
}

/// What the configuration says beats what git knows about the language.
#[test]
fn a_hunk_is_headed_as_the_attribute_says() {
    let old = "class A:\n    def first(self):\n        a\n        b\n        c\n        d\n";
    for (driver, patterns, expected) in [
        ("python", None, "def first(self):"),
        ("python", Some("^class .*"), "class A:"),
        ("own", Some("def ([a-z]+)"), "first"),
        ("python", Some("("), "def first(self):"),
        ("unknown", None, "class A:"),
    ] {
        let fixture = Fixture::new();
        if let Some(patterns) = patterns {
            let key = format!("diff.{driver}.xfuncname");
            fixture.git(["config", &key, patterns]);
        }
        fixture.write(".gitattributes", format!("*.py diff={driver}\n"));
        fixture.commit_file("file.py", old, "Begin");
        fixture.commit_file("file.py", format!("{old}        e\n"), "Change it");
        let (repository, changes) = changes(&fixture);
        let mut reader = repository.content_reader().expect("read contents");
        let read = read(&mut reader, &changes[0], THREE_LINES, false);
        let Ok(Comparison::Text(diff)) = read else {
            panic!("{read:?}");
        };
        let heading = diff.hunks[0].heading.as_slice();
        assert_eq!(heading, expected.as_bytes(), "{driver} {patterns:?}");
    }
}
