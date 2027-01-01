use super::{CommitFilter, PersonPattern, Sieve};
use gitgrs_fixture::Fixture;
use gitgrs_git::{CommitSummary, GitResult, PathFilter, Repository, WalkEvent, WalkRequest};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{collections::HashSet, sync::Arc};

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("a", "1", "one");
    fixture.git(["config", "author.name", "Đỗ Bình"]);
    fixture.commit_file("b", "1", "two");
    fixture.git(["config", "committer.email", "other@example.org"]);
    fixture.commit_file("a", "2", "three");
    fixture
}

fn commits(repository: &Repository) -> GitResult<Vec<CommitSummary>> {
    let request = WalkRequest {
        tips: vec![repository.resolve("main".into())?],
        ..WalkRequest::default()
    };
    let mut commits = Vec::new();
    repository.walk(&request, &Cancel::default(), |event| {
        if let WalkEvent::Commits(batch) = event {
            commits.extend(batch);
        }
        Ok(())
    })?;
    Ok(commits)
}

/// The subjects of the commits that the filter keeps, newest first.
fn kept(filter: impl Fn(&[CommitSummary]) -> CommitFilter) -> Vec<String> {
    let fixture = fixture();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let commits = commits(&repository).expect("list the commits");
    let filter = filter(&commits);
    assert!(filter.is_active());
    let mut sieve = Sieve::new(&repository, &filter);
    let commits = commits.iter();
    let kept = commits.filter(|commit| sieve.keeps(commit).expect("filter the commit"));
    kept.map(|commit| commit.subject.to_string()).collect()
}

fn by_author(pattern: &str) -> Vec<String> {
    kept(|_| CommitFilter {
        author: PersonPattern::new(pattern),
        ..CommitFilter::default()
    })
}

#[test]
fn a_person_is_matched_by_name_and_address() {
    assert_eq!(by_author("đỗ b"), ["three", "two"]);
    assert_eq!(by_author("^a u thor <author@"), ["one"]);
    assert_eq!(by_author("Bình|THOR"), ["three", "two", "one"]);
    let committer = kept(|_| CommitFilter {
        committer: PersonPattern::new(r"\.org>$"),
        ..CommitFilter::default()
    });
    assert_eq!(committer, ["three"]);
}

#[test]
fn a_text_that_is_no_expression_is_matched_as_it_is() {
    assert_eq!(by_author("thor ("), [""; 0]);
    assert_eq!(by_author("(h"), [""; 0]);
    assert!(PersonPattern::new("").is_none());
    let star = PersonPattern::new("*x").expect("it is not empty");
    let identity = |name: &str| gitgrs_git::Identity {
        name: name.into(),
        email: "e".into(),
    };
    assert!(star.is_match(&identity("a*X")) && !star.is_match(&identity("ax")));
}

#[test]
fn both_ends_of_a_time_count() {
    let between = |since: Option<usize>, until: Option<usize>| {
        kept(|commits| CommitFilter {
            since: since.map(|row| commits[row].committed.seconds),
            until: until.map(|row| commits[row].committed.seconds),
            ..CommitFilter::default()
        })
    };
    assert_eq!(between(Some(1), None), ["three", "two"]);
    assert_eq!(between(None, Some(1)), ["two", "one"]);
    assert_eq!(between(Some(1), Some(1)), ["two"]);
}

#[test]
fn every_criterion_has_to_hold() {
    let filtered = kept(|commits| CommitFilter {
        paths: PathFilter::parse("a"),
        decorated: Some(Arc::new(HashSet::from([commits[0].id, commits[1].id]))),
        ..CommitFilter::default()
    });
    assert_eq!(filtered, ["three"]);
}

#[test]
fn a_filter_without_criteria_is_not_active() {
    assert!(!CommitFilter::default().is_active());
}
