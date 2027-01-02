use crate::{PathFilter, RepoPath, Repository};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

fn paths(paths: &[&str]) -> Vec<RepoPath> {
    paths.iter().map(|path| RepoPath::from(*path)).collect()
}

#[test]
fn paths_are_separated_by_spaces() {
    let filter = PathFilter::parse(r#"  src ./a/b/ :!x  :^y/z "with space" :!"q r" "#);
    assert_eq!(filter.include, paths(&["src", "a/b", "with space"]));
    assert_eq!(filter.exclude, paths(&["x", "y/z", "q r"]));
}

#[test]
fn a_mark_without_a_path_is_nothing() {
    for text in ["", "  ", ":!", ":^ ", "/"] {
        assert!(PathFilter::parse(text).is_empty(), "{text:?}");
    }
    assert!(!PathFilter::parse("a").is_empty() && !PathFilter::parse(":!a").is_empty());
    assert_eq!(PathFilter::parse(r#""a b"#).include, paths(&[r#""a"#, "b"]));
}

/// The subjects of the commits that the filter keeps, newest first. Each is named after
/// the one path that it touches.
fn kept(fixture: &Fixture, text: &str) -> Vec<String> {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let filter = PathFilter::parse(text);
    let matcher = repository.path_matcher(&filter);
    let log = fixture.git(["log", "--format=%H"]);
    let commits = log.lines().map(|id| {
        let id = repository.resolve(id.into()).expect("it exists");
        repository.commit(id).expect("read the commit")
    });
    commits
        .filter(|commit| {
            let parent = commit.parents.first().copied();
            matcher
                .is_match(commit.id, parent)
                .expect("compare the trees")
        })
        .map(|commit| commit.message.subject)
        .collect()
}

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    for path in ["a/b/c", "a/b/d", "a/e", "ab", "f"] {
        fixture.commit_file(path, path, path);
    }
    fixture
}

/// What git lists for the same paths, which it treats alike.
fn expected(fixture: &Fixture, text: &str) -> Vec<String> {
    let paths = text.split(' ').map(ToOwned::to_owned);
    let arguments = ["log", "--format=%s", "--"].map(ToOwned::to_owned);
    let log = fixture.git(arguments.into_iter().chain(paths));
    log.lines().map(ToOwned::to_owned).collect()
}

#[test]
fn a_commit_is_kept_like_git_does() {
    let fixture = fixture();
    let cases = [
        "a",
        "a/b",
        "a/b/c",
        "a/b/c f",
        "ab",
        "a :!a/b",
        "a :!a/b/c",
        ":!a",
        ":!a/b :!f",
        "a/b :!a/b/c :!a/b/d",
        "absent",
        "a/b/c/d",
        "a/b :!a",
    ];
    for text in cases {
        assert_eq!(kept(&fixture, text), expected(&fixture, text), "{text}");
    }
}

#[test]
fn a_directory_that_becomes_a_file_is_a_change_of_both() {
    let fixture = fixture();
    fixture.git(["rm", "-r", "--quiet", "a"]);
    fixture.commit_file("a", "1", "a is a file");
    for text in ["a", "a/e", "a :!a/b", ":!a/b"] {
        assert_eq!(kept(&fixture, text), expected(&fixture, text), "{text}");
    }
}

/// Nothing but the excluded file was in the directory.
#[test]
fn a_file_in_the_place_of_a_directory_is_not_what_was_excluded() {
    let fixture = Fixture::new();
    fixture.commit_file("a/b", "1", "a/b");
    fixture.git(["rm", "-r", "--quiet", "a"]);
    fixture.commit_file("a", "1", "a is a file");
    for text in [":!a/b", "a :!a/b"] {
        assert_eq!(kept(&fixture, text), ["a is a file"], "{text}");
        assert_eq!(kept(&fixture, text), expected(&fixture, text), "{text}");
    }
}

#[test]
fn a_path_need_not_be_utf_8() {
    let filter = PathFilter::parse(b":!\"a \xE9\" ././caf\xE9/\xC2\xA0b");
    assert_eq!(filter.exclude, [RepoPath::from(&b"a \xE9"[..])]);
    let include = [&b"caf\xE9"[..], b"b"].map(RepoPath::from);
    assert_eq!(filter.include, include);
}
