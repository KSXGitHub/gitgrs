use crate::{
    CommitId, CommitSummary, GitError, GitResult, Repository, WalkEvent, WalkOrder, WalkRequest,
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fmt::Write, str::FromStr};

fn id(hex: &str) -> CommitId {
    gix::ObjectId::from_str(hex).expect("an id").into()
}

fn ids(fixture: &Fixture, revisions: &[&str]) -> Vec<CommitId> {
    let resolve = |revision: &&str| id(&fixture.git(["rev-parse", revision]));
    revisions.iter().map(resolve).collect()
}

struct Walked {
    commits: Vec<CommitSummary>,
    batches: Vec<usize>,
    restarts: usize,
    result: GitResult<()>,
}

fn walk(fixture: &Fixture, request: &WalkRequest) -> Walked {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let mut walked = Walked {
        commits: Vec::new(),
        batches: Vec::new(),
        restarts: 0,
        result: Ok(()),
    };
    let result = repository.walk(request, &Cancel::default(), |event| {
        match event {
            WalkEvent::Commits(commits) => {
                walked.batches.push(commits.len());
                walked.commits.extend(commits);
            }
            WalkEvent::Restarted => {
                walked.commits.clear();
                walked.restarts += 1;
            }
        }
        Ok(())
    });
    Walked { result, ..walked }
}

/// The ids as `git rev-list` prints them for the same commits.
fn listed(walked: &Walked) -> String {
    let ids: Vec<_> = walked
        .commits
        .iter()
        .map(|commit| commit.id.to_string())
        .collect();
    ids.join("\n")
}

fn branchy() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit("one");
    fixture.git(["branch", "side"]);
    fixture.commit("two");
    fixture.git(["switch", "--quiet", "side"]);
    fixture.commit("three");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit("four");
    fixture.git(["switch", "--quiet", "side"]);
    fixture.commit("five");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.git(["merge", "--quiet", "--no-ff", "--no-edit", "side"]);
    fixture
}

#[test]
fn commits_are_listed_by_time_like_git_does() {
    let fixture = branchy();
    let request = WalkRequest {
        tips: ids(&fixture, &["main", "side"]),
        ..WalkRequest::default()
    };
    let walked = walk(&fixture, &request);
    assert_eq!(
        listed(&walked),
        fixture.git(["rev-list", "--date-order", "main"]),
    );
    assert_eq!(walked.restarts, 0);
}

#[test]
fn commits_are_listed_by_topology_like_git_does() {
    let fixture = branchy();
    let request = WalkRequest {
        tips: ids(&fixture, &["main"]),
        order: WalkOrder::Topology,
        ..WalkRequest::default()
    };
    let expected = fixture.git(["rev-list", "--topo-order", "main"]);
    assert_eq!(listed(&walk(&fixture, &request)), expected);
}

#[test]
fn hidden_commits_hide_their_ancestors() {
    let fixture = branchy();
    for order in [WalkOrder::Time, WalkOrder::Topology] {
        let request = WalkRequest {
            tips: ids(&fixture, &["main"]),
            hidden: ids(&fixture, &["side"]),
            order,
        };
        let expected = fixture.git(["rev-list", "--date-order", "main", "^side"]);
        assert_eq!(listed(&walk(&fixture, &request)), expected, "{order:?}");
    }
}

/// The clock of whoever made the second commit was years behind.
#[test]
fn a_commit_older_than_its_parent_still_comes_first() {
    let fixture = Fixture::new();
    let parent = fixture.commit("parent");
    let tree = fixture.git(["rev-parse", "HEAD^{tree}"]);
    let raw = format!(
        "tree {tree}\nparent {parent}\nauthor A <a> 5 +0000\ncommitter A <a> 5 +0000\n\nskewed\n",
    );
    fixture.write("raw", raw);
    let skewed = fixture.git(["hash-object", "-t", "commit", "-w", "raw"]);
    let request = WalkRequest {
        tips: vec![id(&parent), id(&skewed)],
        ..WalkRequest::default()
    };
    let walked = walk(&fixture, &request);
    assert_eq!(listed(&walked), format!("{skewed}\n{parent}"));
    assert_eq!(walked.restarts, 1);
}

#[test]
fn a_summary_holds_what_a_list_shows() {
    let fixture = Fixture::new();
    let first = id(&fixture.commit("first"));
    fixture.git(["config", "author.name", "Nguyễn"]);
    fixture.commit("second\nline\n\nbody");
    let request = WalkRequest {
        tips: ids(&fixture, &["main"]),
        ..WalkRequest::default()
    };
    let commits = walk(&fixture, &request).commits;
    let [second, _] = commits.as_slice() else {
        panic!("two commits, not {}", commits.len());
    };
    assert_eq!(second.parents, [first]);
    assert_eq!(&*second.subject, "second line");
    assert_eq!(second.author.name, "Nguyễn");
    assert_eq!(second.committer.name, "A U Thor");
    assert_eq!(second.committed.offset_seconds, 25_200);
}

/// A linear history of `count` commits, made by one process.
fn long(count: u32) -> Fixture {
    let fixture = Fixture::new();
    let mut stream = String::new();
    for index in 1..=count {
        let time = 1_000_000 + index;
        writeln!(
            stream,
            "commit refs/heads/main\ncommitter A <a> {time} +0000\ndata 1\nx",
        )
        .expect("writing to a string works");
    }
    fixture.write("stream", stream);
    let path = fixture.join("stream");
    let feature = format!("git fast-import --quiet < '{}'", path.display());
    fixture.git(["-c", &format!("alias.feed=!{feature}"), "feed"]);
    fixture
}

#[test]
fn the_first_batch_fills_a_window_and_later_ones_are_larger() {
    let fixture = long(1000);
    let request = WalkRequest {
        tips: ids(&fixture, &["main"]),
        ..WalkRequest::default()
    };
    let walked = walk(&fixture, &request);
    assert_eq!(walked.commits.len(), 1000);
    assert_eq!(walked.batches.first(), Some(&super::FIRST_BATCH));
    assert!(walked.batches.len() < 5, "{:?}", walked.batches);
}

#[test]
fn a_cancelled_walk_stops_at_once() {
    let fixture = long(1000);
    let request = WalkRequest {
        tips: ids(&fixture, &["main"]),
        ..WalkRequest::default()
    };
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let cancel = Cancel::default();
    let mut count = 0;
    let result = repository.walk(&request, &cancel, |event| {
        if let WalkEvent::Commits(commits) = event {
            count += commits.len();
        }
        cancel.cancel();
        Ok(())
    });
    assert!(matches!(result, Err(GitError::Cancelled)));
    assert_eq!(count, super::FIRST_BATCH);
}

#[test]
fn the_commits_before_a_missing_one_are_listed() {
    let fixture = Fixture::new();
    let missing = fixture.commit("one");
    let second = fixture.commit("two");
    let (directory, file) = missing.split_at_checked(2).expect("an id");
    let object = fixture.join(".git/objects").join(directory).join(file);
    std::fs::remove_file(object).expect("remove the object");
    let request = WalkRequest {
        tips: vec![id(&second)],
        ..WalkRequest::default()
    };
    let walked = walk(&fixture, &request);
    assert!(walked.result.is_err());
    assert_eq!(listed(&walked), second);
}

#[test]
fn a_shallow_clone_ends_where_it_was_cut() {
    let fixture = long(5);
    let clones = Fixture::empty_directory();
    let source = format!("file://{}", fixture.path().display());
    clones.git(["clone", "--quiet", "--depth=2", &source, "."]);
    let request = WalkRequest {
        tips: ids(&clones, &["HEAD"]),
        ..WalkRequest::default()
    };
    let walked = walk(&clones, &request);
    walked.result.expect("nothing is missing");
    let parents: Vec<_> = walked
        .commits
        .iter()
        .map(|commit| commit.parents.len())
        .collect();
    assert_eq!(parents, [1, 0]);
}

#[test]
fn no_tips_list_nothing() {
    let fixture = Fixture::new();
    let walked = walk(&fixture, &WalkRequest::default());
    walked.result.expect("nothing to go wrong");
    assert_eq!(walked.batches, []);
}
