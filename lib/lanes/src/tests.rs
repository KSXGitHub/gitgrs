use crate::{COLOURS, Commit, Edge, LaneIndex, Lanes, Node, Row};
use pretty_assertions::assert_eq;
use proptest::prelude::*;

/// The rows of a history, whose commits are numbered from 0 in the order listed.
fn rows(history: &[&[u32]], patience: Option<u32>) -> Vec<Row> {
    rows_below(&mut Lanes::default(), history, patience)
}

fn rows_below(lanes: &mut Lanes, history: &[&[u32]], patience: Option<u32>) -> Vec<Row> {
    let mut rows = Vec::new();
    for (node, parents) in (0..).zip(history) {
        let parents: Vec<_> = parents.iter().copied().map(Node).collect();
        rows.push(lanes.place(Commit {
            node: Node(node),
            parents: &parents,
            patience,
        }));
    }
    rows
}

fn edges(row: &Row) -> Vec<(usize, usize, u8)> {
    let triple = |edge: &Edge| (edge.from.0, edge.to.0, edge.colour);
    row.edges.iter().map(triple).collect()
}

fn dots(rows: &[Row]) -> Vec<(usize, u8)> {
    rows.iter().map(|row| (row.dot.0, row.colour)).collect()
}

#[test]
fn a_linear_history_stays_in_one_lane() {
    let rows = rows(&[&[1], &[2], &[]], None);
    assert_eq!(dots(&rows), [(0, 0), (0, 0), (0, 0)]);
    assert_eq!(
        rows.iter().map(edges).collect::<Vec<_>>(),
        [vec![(0, 0, 0)], vec![(0, 0, 0)], vec![]],
    );
    assert_eq!(
        rows.iter().map(|row| row.is_tip).collect::<Vec<_>>(),
        [true, false, false],
    );
}

#[test]
fn a_merge_opens_a_lane_that_ends_at_the_common_parent() {
    let rows = rows(&[&[1, 2], &[3], &[3], &[]], None);
    assert_eq!(dots(&rows), [(0, 0), (0, 0), (1, 1), (0, 0)]);
    assert_eq!(edges(&rows[0]), [(0, 0, 0), (0, 1, 1)]);
    assert_eq!(edges(&rows[1]), [(0, 0, 0), (1, 1, 1)]);
    assert_eq!(edges(&rows[2]), [(0, 0, 0), (1, 0, 1)]);
}

#[test]
fn lanes_right_of_one_that_ends_move_left() {
    let rows = rows(&[&[3], &[3], &[4], &[], &[]], None);
    assert_eq!(edges(&rows[1]), [(0, 0, 0), (1, 0, 1)]);
    assert_eq!(rows[2].dot.0, 1);
}

#[test]
fn of_two_lanes_for_one_commit_the_left_one_stays() {
    let rows = rows(&[&[2], &[3], &[3], &[]], None);
    assert_eq!(edges(&rows[2]), [(0, 0, 0), (1, 0, 1)]);
}

#[test]
fn an_octopus_merge_leads_to_every_parent() {
    let rows = rows(&[&[1, 2, 3], &[], &[], &[]], None);
    assert_eq!(edges(&rows[0]), [(0, 0, 0), (0, 1, 1), (0, 2, 2)]);
}

#[test]
fn a_merge_of_a_commit_on_screen_uses_its_lane() {
    let rows = rows(&[&[2], &[3, 2], &[], &[]], None);
    assert_eq!(edges(&rows[1]), [(0, 0, 0), (1, 1, 1), (1, 0, 0)]);
}

#[test]
fn a_reserved_lane_is_blank_until_a_line_leads_there() {
    let mut lanes = Lanes::default();
    assert_eq!(lanes.reserve(Node(2)).0, 0);
    assert_eq!(lanes.reserve(Node(2)).0, 0);
    let rows = rows_below(&mut lanes, &[&[1], &[2], &[3], &[]], None);
    assert_eq!(edges(&rows[0]), [(1, 1, 1)]);
    assert_eq!(edges(&rows[1]), [(1, 0, 1)]);
    assert_eq!(
        (rows[2].dot.0, rows[2].is_tip, rows[2].colour),
        (0, false, 0),
    );
    assert_eq!(edges(&rows[2]), [(0, 0, 0)]);
}

#[test]
fn a_reserved_lane_without_a_line_starts_at_its_commit() {
    let mut lanes = Lanes::default();
    lanes.reserve(Node(1));
    let rows = rows_below(&mut lanes, &[&[2], &[2], &[]], Some(0));
    assert_eq!((rows[1].dot.0, rows[1].is_tip), (0, true));
}

#[test]
fn a_lane_is_parked_when_patience_runs_out_and_opens_again_at_its_commit() {
    let rows = rows(&[&[4], &[2], &[3], &[4], &[]], Some(2));
    let parked: Vec<_> = rows.iter().map(|row| row.parked.as_slice()).collect();
    assert_eq!(parked, [&[][..], &[], &[], &[LaneIndex(0)], &[]]);
    assert_eq!(edges(&rows[3]), [(1, 0, 1)]);
    assert_eq!((rows[4].dot.0, rows[4].is_tip), (0, false));
}

#[test]
fn a_parked_lane_without_another_line_ends_in_a_tip() {
    let rows = rows(&[&[3], &[2], &[], &[]], Some(1));
    assert_eq!(rows[2].parked, [LaneIndex(0)]);
    assert_eq!((rows[3].dot.0, rows[3].is_tip), (0, true));
}

/// A commit that a lane meets on the way starts its patience again.
#[test]
fn a_busy_lane_is_never_parked() {
    let rows = rows(&[&[5], &[2, 5], &[3, 5], &[4, 5], &[], &[]], Some(1));
    assert!(rows.iter().all(|row| row.parked.is_empty()));
}

#[test]
fn the_patience_with_a_lane_starts_again_at_its_own_commit() {
    let rows = rows(&[&[2], &[3], &[5], &[4], &[], &[]], Some(2));
    assert!(rows.iter().all(|row| row.parked.is_empty()), "{rows:?}");
}

#[test]
fn colours_start_over_after_the_last() {
    let mut lanes = Lanes::default();
    for node in 0..=u32::from(COLOURS) {
        lanes.reserve(Node(node));
    }
    let colours: Vec<_> = lanes.lanes.iter().map(|lane| lane.colour).collect();
    assert_eq!(colours[12..], [12, 13, 0]);
    assert_eq!(lanes.width(), 15);
}

/// The parents of each commit, as distances down the list.
fn histories() -> impl Strategy<Value = Vec<Vec<u32>>> {
    prop::collection::vec(prop::collection::vec(1_u32..12, 0..4), 1..60)
}

proptest! {
    #[test]
    fn only_a_commit_without_children_is_a_tip(distances in histories()) {
        let last = u32::try_from(distances.len()).expect("a short list") - 1;
        let mut history = Vec::new();
        for (node, distances) in (0..).zip(&distances) {
            let parents = distances.iter().map(|distance| node + distance);
            history.push(parents.filter(|parent| *parent <= last).collect::<Vec<_>>());
        }
        let history: Vec<_> = history.iter().map(Vec::as_slice).collect();
        for (node, row) in (0..).zip(rows(&history, None)) {
            let has_child = history.iter().any(|parents| parents.contains(&node));
            prop_assert_eq!(row.is_tip, !has_child);
        }
    }
}
