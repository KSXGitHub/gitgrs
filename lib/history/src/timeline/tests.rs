use crate::{CommitRow, GraphRow, History, HistoryEvent, HistoryRequest, load};
use gitgrs_fixture::Fixture;
use gitgrs_git::{CommitId, Repository, WalkRequest};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fmt::Write, ops::Range, str::FromStr, sync::LazyLock};

const COUNT: usize = 6000;

/// Two branches that take turns and merge now and then, in more than one chunk.
static HISTORY: LazyLock<History> = LazyLock::new(|| {
    let fixture = Fixture::new();
    let mut stream = String::new();
    for index in 1..=COUNT {
        let branch = if index % 2 == 0 { "main" } else { "side" };
        writeln!(stream, "commit refs/heads/{branch}\nmark :{index}").expect("write");
        writeln!(stream, "committer A <a> {} +0000\ndata 1\nx", 1000 + index).expect("write");
        if index == 2 || index % 50 == 0 {
            writeln!(stream, "merge :{}", index - 1).expect("write");
        }
    }
    fixture.write("stream", stream);
    let feed = format!(
        "alias.feed=!git fast-import --quiet < '{}'",
        fixture.join("stream").display(),
    );
    fixture.git(["-c", &feed, "feed"]);
    let tip = |branch| {
        CommitId::from(gix::ObjectId::from_str(&fixture.git(["rev-parse", branch])).expect("an id"))
    };
    let request = HistoryRequest {
        walk: WalkRequest {
            tips: vec![tip("main"), tip("side")],
            ..WalkRequest::default()
        },
        patience: Some(20),
        ..HistoryRequest::default()
    };
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let mut history = History::default();
    let result = load(&repository, &request, &Cancel::default(), |event| {
        if let HistoryEvent::Chunk(chunk) = event {
            history.push(chunk);
        }
    });
    result.expect("load the history");
    history
});

fn graph(history: &History, rows: Range<usize>) -> Vec<GraphRow> {
    history.graph(CommitRow(rows.start)..CommitRow(rows.end))
}

#[test]
fn every_row_has_the_commit_whose_position_it_is() {
    assert_eq!(HISTORY.row_count(), COUNT);
    assert!(HISTORY.chunks().len() > 1);
    for row in 0..COUNT {
        let commit = HISTORY.commit(CommitRow(row)).expect("a commit");
        let seconds = i64::try_from(1000 + COUNT - row).expect("a small number");
        assert_eq!(commit.committed.seconds, seconds);
        assert_eq!(HISTORY.position(commit.id), Some(CommitRow(row)));
    }
    assert_eq!(HISTORY.commit(CommitRow(COUNT)), None);
}

#[test]
fn an_absent_commit_has_no_position() {
    let id = gix::ObjectId::from_str("0123456789012345678901234567890123456789").expect("an id");
    assert_eq!(HISTORY.position(id.into()), None);
    assert_eq!(History::default().position(id.into()), None);
}

/// A part of the graph looks the same whichever row it starts at.
#[test]
fn a_part_of_the_graph_equals_that_part_of_the_whole() {
    let whole = graph(&HISTORY, 0..COUNT);
    assert_eq!(whole.len(), COUNT);
    assert!(whole.iter().any(|graph| graph.row.dot.0 > 0));
    let second = HISTORY.first_row(1);
    for start in [
        0,
        1,
        second - 1,
        second,
        second + 255,
        second + 256,
        second + 300,
        COUNT - 10,
    ] {
        let end = COUNT.min(start + 30);
        assert_eq!(graph(&HISTORY, start..end), whole[start..end], "{start}");
    }
}

#[test]
fn a_graph_ends_with_the_list() {
    assert_eq!(graph(&HISTORY, COUNT - 2..COUNT + 5).len(), 2);
    assert_eq!(graph(&HISTORY, COUNT..COUNT + 5), []);
    assert_eq!(graph(&HISTORY, 5..5), []);
    assert_eq!(graph(&History::default(), 0..5), []);
}
