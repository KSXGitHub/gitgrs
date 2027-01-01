use super::{HistoryEvent, HistoryRequest, load};
use crate::{CommitFilter, History};
use gitgrs_fixture::Fixture;
use gitgrs_git::{CommitId, GitError, PathFilter, Repository, WalkRequest};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, str::FromStr};

fn open(fixture: &Fixture) -> Repository {
    Repository::open(fixture.path()).expect("open the repository")
}

fn resolve(fixture: &Fixture, revision: &str) -> CommitId {
    let hex = fixture.git(["rev-parse", revision]);
    gix::ObjectId::from_str(&hex).expect("an id").into()
}

fn from(fixture: &Fixture, tips: &[&str]) -> HistoryRequest {
    HistoryRequest {
        walk: WalkRequest {
            tips: tips.iter().map(|tip| resolve(fixture, tip)).collect(),
            ..WalkRequest::default()
        },
        ..HistoryRequest::default()
    }
}

/// The list, and the last count of examined commits.
fn loaded(fixture: &Fixture, request: &HistoryRequest) -> (History, usize) {
    let mut history = History::default();
    let mut last = 0;
    let result = load(
        &open(fixture),
        request,
        &Cancel::default(),
        |event| match event {
            HistoryEvent::Chunk(chunk) => history.push(chunk),
            HistoryEvent::Examined(count) => last = count,
            HistoryEvent::Restarted => history = History::default(),
        },
    );
    result.expect("load the history");
    (history, last)
}

fn subjects(history: &History) -> Vec<&str> {
    let commits = (0..history.row_count()).map(|row| history.commit(row).expect("a commit"));
    commits.map(|commit| &*commit.subject).collect()
}

fn dots(history: &History) -> Vec<usize> {
    let graph = history.graph(0..history.row_count());
    graph.iter().map(|row| row.dot).collect()
}

/// `main` and `side` both start at the first commit, and `side` is the newer one.
fn fork() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("a", "1", "base");
    fixture.git(["branch", "side"]);
    fixture.commit_file("b", "1", "main");
    fixture.git(["switch", "--quiet", "side"]);
    fixture.commit_file("c", "1", "side");
    fixture
}

#[test]
fn branches_have_lanes_of_their_own() {
    let fixture = fork();
    let (history, examined) = loaded(&fixture, &from(&fixture, &["main", "side"]));
    assert_eq!(subjects(&history), ["side", "main", "base"]);
    assert_eq!((dots(&history), examined), (vec![0, 1, 0], 3));
}

#[test]
fn a_mainline_has_the_leftmost_lane() {
    let fixture = fork();
    let request = HistoryRequest {
        mainline: vec![resolve(&fixture, "main~1"), resolve(&fixture, "main")],
        ..from(&fixture, &["main", "side"])
    };
    assert_eq!(dots(&loaded(&fixture, &request).0), [1, 0, 0]);
}

#[test]
fn a_filtered_list_has_dots_but_no_lines() {
    let fixture = fork();
    let request = HistoryRequest {
        filter: CommitFilter {
            paths: PathFilter::parse("a c"),
            ..CommitFilter::default()
        },
        mainline: vec![resolve(&fixture, "main")],
        ..from(&fixture, &["main", "side"])
    };
    let (history, examined) = loaded(&fixture, &request);
    assert_eq!(subjects(&history), ["side", "base"]);
    assert_eq!((dots(&history), examined), (vec![0, 0], 3));
    let edges = history.graph(0..2).into_iter().map(|row| row.edges.len());
    assert_eq!(edges.collect::<Vec<_>>(), [0, 0]);
}

#[test]
fn a_line_ends_when_patience_does() {
    let fixture = Fixture::new();
    fixture.commit("base");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.git(["switch", "--quiet", "main"]);
    for index in 0..10 {
        fixture.commit(&index.to_string());
    }
    fixture.git(["switch", "--quiet", "side"]);
    fixture.commit("side");
    let mut request = from(&fixture, &["main", "side"]);
    let is_parked = |request: &HistoryRequest| {
        let (history, _) = loaded(&fixture, request);
        let graph = history.graph(0..history.row_count());
        graph.iter().any(|row| !row.parked.is_empty())
    };
    assert!(!is_parked(&request));
    request.patience = Some(5);
    assert!(is_parked(&request));
}

/// The commit of the child says that it was made before its parent.
#[test]
fn a_restarted_walk_restarts_the_list() {
    let fixture = Fixture::new();
    let parent = fixture.commit("parent");
    let tree = fixture.git(["rev-parse", "HEAD^{tree}"]);
    let person = "A <a> 5 +0000";
    let raw =
        format!("tree {tree}\nparent {parent}\nauthor {person}\ncommitter {person}\n\nchild\n");
    fixture.write("raw", raw);
    let child = fixture.git(["hash-object", "-t", "commit", "-w", "raw"]);
    fixture.git(["branch", "child", &child]);
    let (history, examined) = loaded(&fixture, &from(&fixture, &["main", "child"]));
    assert_eq!((subjects(&history), examined), (vec!["child", "parent"], 2));
    assert_eq!(dots(&history), [0, 0]);
}

#[test]
fn a_failing_filter_ends_the_list() {
    let fixture = fork();
    let tree = fixture.git(["rev-parse", "main^{tree}"]);
    let (directory, file) = tree.split_at_checked(2).expect("an id");
    let object = fixture.join(".git/objects").join(directory).join(file);
    fs::remove_file(object).expect("remove the object");
    let request = HistoryRequest {
        filter: CommitFilter {
            paths: PathFilter::parse("a"),
            ..CommitFilter::default()
        },
        ..from(&fixture, &["main"])
    };
    let result = load(&open(&fixture), &request, &Cancel::default(), |_| {});
    assert!(matches!(result, Err(GitError::Library(_))), "{result:?}");
}
