use super::{Ancestry, commit_graph};
use crate::{Credentials, NoPrompt, RemoteError, RemoteResult, Session};
use gitgrs_fixture::Fixture;
use gix::{
    ObjectId, Repository, Result,
    objs::{Data, Find},
    oid,
};
use pretty_assertions::assert_eq;
use std::cell::Cell;

/// Counts what is read from a repository, and cancels the session at one of the reads.
struct Reads<'a> {
    repository: &'a Repository,
    session: &'a Session,
    count: &'a Cell<usize>,
    last: Option<usize>,
}

impl Find for Reads<'_> {
    fn try_find<'a>(&self, id: &oid, buffer: &'a mut Vec<u8>) -> Result<Option<Data<'a>>> {
        self.count.set(self.count.get().saturating_add(1));
        if self.last == Some(self.count.get()) {
            self.session.cancel.cancel();
        }
        self.repository.objects.try_find(id, buffer)
    }
}

fn session() -> Session {
    Session::new(Credentials::new(NoPrompt))
}

fn open(fixture: &Fixture) -> Repository {
    gix::open(fixture.path()).expect("the fixture is a repository")
}

fn id(fixture: &Fixture, name: &str) -> ObjectId {
    let id = fixture.git(["rev-parse", name]);
    id.parse().expect("git prints an id")
}

/// A `main` of 20 commits, and two branches with a commit of their own on the first one.
fn history() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("file", "0", "root");
    fixture.git(["tag", "root"]);
    for number in 1..20 {
        fixture.commit_file("file", number.to_string(), "more");
    }
    for name in ["one", "two"] {
        let tree = ["commit-tree", "-p", "root", "-m", name, "root^{tree}"];
        let commit = fixture.git(tree);
        fixture.git(["branch", name, &commit]);
    }
    fixture
}

/// Ask whether `main` has each of these, and say how many objects each question reads.
fn ask(fixture: &Fixture, names: &[&str], last: Option<usize>) -> Vec<(RemoteResult<bool>, usize)> {
    let (repository, session, count) = (open(fixture), session(), Cell::new(0));
    let reads = Reads {
        repository: &repository,
        session: &session,
        count: &count,
        last,
    };
    let commit_graph = commit_graph(&repository);
    let mut ancestry = Ancestry::over(reads, commit_graph.as_ref(), &session);
    let main = id(fixture, "main");
    names
        .iter()
        .map(|name| {
            let answer = ancestry.is_ancestor(id(fixture, name), main);
            (answer, count.take())
        })
        .collect()
}

fn answers(asked: Vec<(RemoteResult<bool>, usize)>) -> Vec<(bool, usize)> {
    let answer = |answer: RemoteResult<bool>| answer.expect("the history can be read");
    asked
        .into_iter()
        .map(|(asked, count)| (answer(asked), count))
        .collect()
}

#[test]
fn a_commit_is_read_for_the_first_question_alone() {
    let asked = ask(&history(), &["one", "two", "root", "main"], None);
    // The 20 commits of `main` and the one of the branch, and then the one of the other.
    let expected = [(false, 21), (false, 1), (true, 0), (true, 0)];
    assert_eq!(answers(asked), expected);
}

#[test]
fn a_cancellation_ends_a_walk() {
    let asked = ask(&history(), &["one", "two"], Some(5));
    let counts = asked.iter().map(|(_, count)| *count).collect::<Vec<_>>();
    assert_eq!(counts, [5, 0]);
    for (answer, _) in asked {
        assert!(matches!(answer, Err(RemoteError::Cancelled)), "{answer:?}");
    }
}

#[test]
fn nothing_is_read_that_the_commit_graph_has() {
    let history = history();
    history.git(["commit-graph", "write", "--reachable"]);
    let asked = ask(&history, &["one", "root"], None);
    assert_eq!(answers(asked), [(false, 0), (true, 0)]);
}

#[test]
fn a_damaged_commit_graph_is_left_alone() {
    let history = history();
    history.write(".git/objects/info/commit-graph", "damaged");
    let asked = ask(&history, &["one", "root"], None);
    assert_eq!(answers(asked), [(false, 21), (true, 0)]);
}
