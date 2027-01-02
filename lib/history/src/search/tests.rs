use super::{SearchQuery, search};
use crate::{Chunk, HistoryEvent, HistoryRequest, load};
use gitgrs_fixture::Fixture;
use gitgrs_git::{GitError, Repository, WalkRequest};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, sync::Arc};

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit("fix(ui): one\n\nThe body says Xin Chào.");
    fixture.git(["config", "author.name", "Nguyễn"]);
    fixture.commit("two");
    fixture.git(["config", "committer.email", "other@example.org"]);
    fixture.commit("FIX: three");
    fixture
}

fn chunks(repository: &Repository) -> Vec<Arc<Chunk>> {
    let request = HistoryRequest {
        walk: WalkRequest {
            tips: vec![repository.resolve("main".into()).expect("it exists")],
            ..WalkRequest::default()
        },
        ..HistoryRequest::default()
    };
    let mut chunks = Vec::new();
    let result = load(repository, &request, &Cancel::default(), |event| {
        if let HistoryEvent::Chunk(chunk) = event {
            chunks.push(chunk);
        }
    });
    result.expect("load the history");
    chunks
}

fn found(fixture: &Fixture, text: &str) -> Vec<usize> {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let query = SearchQuery::new(text).expect("it is not blank");
    let chunks = chunks(&repository);
    let mut found = Vec::new();
    let result = search(
        &repository,
        &chunks,
        &query,
        &Cancel::default(),
        |matches| found.push(matches.rows),
    );
    result.expect("search the history");
    found.concat()
}

#[test]
fn a_commit_is_found_by_anything_it_says() {
    let fixture = fixture();
    assert_eq!(found(&fixture, "fix"), [0, 2]);
    assert_eq!(found(&fixture, "xin chao"), [2]);
    assert_eq!(found(&fixture, "nguyen"), [0, 1]);
    assert_eq!(found(&fixture, "author@example"), [0, 1, 2]);
    assert_eq!(found(&fixture, "other@"), [0]);
    assert_eq!(found(&fixture, "four"), [0; 0]);
}

#[test]
fn a_commit_is_found_by_the_start_of_its_id() {
    let fixture = fixture();
    let id = fixture.git(["rev-parse", "HEAD~1"]);
    let short = id.get(..7).expect("an id").to_ascii_uppercase();
    assert_eq!(found(&fixture, &format!(" {id} ")), [1]);
    assert_eq!(found(&fixture, &short), [1]);
    assert_eq!(found(&fixture, &format!("{id}0")), [0; 0]);
    assert_eq!(found(&fixture, id.get(1..).expect("an id")), [0; 0]);
}

/// Each chunk has one match in another row.
#[test]
fn the_rows_come_chunk_by_chunk() {
    let fixture = fixture();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let [chunk] = chunks(&repository).try_into().expect("one chunk");
    let query = SearchQuery::new("two").expect("it is not blank");
    let mut found = Vec::new();
    let many = vec![chunk; 20];
    let result = search(&repository, &many, &query, &Cancel::default(), |matches| {
        found.push(matches.rows)
    });
    result.expect("search the history");
    assert_eq!(found, vec![vec![1]; 20]);
}

/// The list has read every commit by then, and a search reads only the message again.
#[test]
fn a_search_goes_on_past_a_commit_that_cannot_be_read() {
    let fixture = fixture();
    fixture.commit("four\n\nThe body says Xin Chào as well.");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let chunks = chunks(&repository);
    let id = fixture.git(["rev-parse", "HEAD~1"]);
    let (directory, file) = id.split_at_checked(2).expect("an id");
    let object = fixture.join(".git/objects").join(directory).join(file);
    fs::remove_file(object).expect("delete a commit");
    let search = |text: &str| {
        let query = SearchQuery::new(text).expect("it is not blank");
        let mut found = Vec::new();
        let result = search(
            &repository,
            &chunks,
            &query,
            &Cancel::default(),
            |matches| {
                found.push((matches.rows, matches.unreadable));
            },
        );
        result.expect("search the history");
        found
    };
    assert_eq!(search("xin chao"), [(vec![0, 3], 1)]);
    assert_eq!(search("three"), [(vec![1], 0)]);
}

#[test]
fn a_cancelled_search_says_so() {
    let fixture = fixture();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let query = SearchQuery::new("two").expect("it is not blank");
    let cancel = Cancel::default();
    cancel.cancel();
    let result = search(&repository, &chunks(&repository), &query, &cancel, |_| {});
    assert!(matches!(result, Err(GitError::Cancelled)));
}

#[test]
fn a_blank_text_is_no_query() {
    assert_eq!(SearchQuery::new("  "), None);
}
