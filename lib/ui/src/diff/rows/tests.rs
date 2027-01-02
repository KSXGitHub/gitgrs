use super::{DiffRows, Side};
use crate::{
    diff::content::{Comparison, DiffOptions, TextDiff, read},
    text::{RowIndex, TextRows},
};
use gitgrs_diff::{Hunk, Version};
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::sync::Arc;
use text_block_macros::text_block_fnl;

const OLD: &str = text_block_fnl! {
    "first"
    "let sum = left + right;"
    "gone"
    "last"
};
const NEW: &str = text_block_fnl! {
    "first"
    "let sum = left - right;"
    "last"
    "more"
};

fn diff() -> Arc<TextDiff> {
    compare(OLD, NEW)
}

fn compare(old: impl AsRef<[u8]>, new: impl AsRef<[u8]>) -> Arc<TextDiff> {
    let fixture = Fixture::new();
    fixture.commit_file("file", old, "Begin");
    fixture.commit_file("file", new, "Change");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let tree = |revision: &str| {
        let id = repository.resolve(revision.into()).expect("resolve it");
        repository.commit(id).expect("read the commit").tree
    };
    let changes = repository.tree_changes(tree("HEAD~1"), tree("HEAD"), &Cancel::default());
    let changes = changes.expect("compare the trees");
    let mut reader = repository.content_reader().expect("read contents");
    match read(&mut reader, &changes[0], DiffOptions::default(), false) {
        Ok(Comparison::Text(diff)) => Arc::new(diff),
        other => panic!("no text: {other:?}"),
    }
}

fn rows_of(rows: &DiffRows) -> impl Iterator<Item = RowIndex> {
    (0..rows.count()).map(RowIndex)
}

fn texts(rows: &DiffRows) -> Vec<String> {
    rows_of(rows)
        .map(|row| rows.text(row).into_owned())
        .collect()
}

#[test]
fn one_column_shows_what_was_removed_above_what_was_added() {
    let rows = DiffRows::new(diff(), Side::Both, None);
    let expected = [
        "@@ -1,4 +1,4 @@",
        "first",
        "let sum = left + right;",
        "gone",
        "let sum = left - right;",
        "last",
        "more",
    ];
    assert_eq!(texts(&rows), expected);
    assert!(rows_of(&rows).all(|row| rows.neighbour(row).is_none()));
}

#[test]
fn two_columns_have_the_same_lines_beside_each_other() {
    let diff = diff();
    let old = DiffRows::new(Arc::clone(&diff), Side::Only(Version::Old), None);
    let new = DiffRows::new(diff, Side::Only(Version::New), None);
    let (old_texts, new_texts) = (texts(&old), texts(&new));
    let pairs: Vec<_> = old_texts.iter().zip(&new_texts).skip(1).collect();
    let pairs: Vec<_> = pairs
        .iter()
        .map(|(old, new)| (old.as_str(), new.as_str()))
        .collect();
    let expected = [
        ("first", "first"),
        ("let sum = left + right;", "let sum = left - right;"),
        ("gone", ""),
        ("last", "last"),
        ("", "more"),
    ];
    assert_eq!(pairs, expected);
    let neighbours = rows_of(&old).map(|row| old.neighbour(row).unwrap().into_owned());
    assert_eq!(neighbours.collect::<Vec<_>>(), new_texts);
    let has_line = |rows: &DiffRows| rows_of(rows).map(|row| rows.has_line(row)).collect();
    let lines: [Vec<bool>; 2] = [has_line(&old), has_line(&new)];
    assert_eq!(lines[0], [true, true, true, true, true, false]);
    assert_eq!(lines[1], [true, true, true, false, true, true]);
}

#[test]
fn the_part_that_differs_is_found_where_lines_match_one_by_one() {
    let (old, new) = (
        "let sum = 1;\nlet one = 2;\n",
        "let sum = 20;\nlet two = 2;\n",
    );
    let rows = DiffRows::new(compare(old, new), Side::Both, None);
    let part = |row: RowIndex| Some(rows.text(row).get(rows.part(row)?)?.to_owned());
    let parts: Vec<_> = rows_of(&rows).map(part).collect();
    let expected = [None, Some("1"), Some("one"), Some("20"), Some("two")];
    assert_eq!(parts, expected.map(|part| part.map(ToOwned::to_owned)));
}

#[test]
fn no_part_is_marked_where_two_lines_gave_way_to_one() {
    let rows = DiffRows::new(diff(), Side::Both, None);
    assert!(rows_of(&rows).all(|row| rows.part(row).is_none()));
}

#[test]
fn text_that_is_not_utf8_keeps_its_letters() {
    let diff = compare(b"le caf\xe9 noir\n", b"le caf\xe9 br\xfbl\xe9\n");
    let heading = b"na\xefve()".to_vec();
    let hunk = Hunk {
        heading,
        ..diff.hunks[0].clone()
    };
    assert_eq!(diff.header(&hunk), "@@ -1 +1 @@ naïve()");
    let rows = DiffRows::new(diff, Side::Both, None);
    assert_eq!(
        texts(&rows),
        ["@@ -1 +1 @@", "le café noir", "le café brûlé"],
    );
    let part = rows.part(RowIndex(2)).expect("a part differs");
    assert_eq!(rows.text(RowIndex(2)).get(part), Some("brûlé"));
}
