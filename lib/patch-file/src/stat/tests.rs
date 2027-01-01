use super::{Change, Entry, Stat, scaled};
use gitgrs_diff::LineStat;
use pretty_assertions::assert_eq;

fn lines(label: &str, added: u32, removed: u32) -> Entry {
    Entry {
        label: label.to_owned(),
        change: Change::Lines(LineStat { added, removed }),
    }
}

#[test]
fn files_are_listed_with_their_sum() {
    let binary = Entry {
        label: "b".to_owned(),
        change: Change::Bytes { old: 0, new: 9 },
    };
    let mut output = Vec::new();
    let stat = Stat(vec![lines("long", 1, 2), binary]);
    stat.write(&mut output).unwrap();
    let expected = " long | 3 +--\n b    | Bin 0 -> 9 bytes\n 2 files changed, 1 insertion(+), 2 deletions(-)\n\n";
    assert_eq!(String::from_utf8(output).unwrap(), expected);
}

#[test]
fn a_name_can_be_longer_than_any_column() {
    let long = "x".repeat(70_000);
    let mut output = Vec::new();
    let stat = Stat(vec![lines(&long, 1, 0), lines("short", 1, 0)]);
    stat.write(&mut output).unwrap();
    let text = String::from_utf8(output).unwrap();
    let mut rows = text.lines();
    assert_eq!(rows.next().unwrap(), format!(" {long} | 1 +"));
    assert_eq!(rows.next().unwrap().find('|'), Some(202));
}

#[test]
fn a_graph_is_never_too_wide_and_never_hides_a_change() {
    assert_eq!(scaled(40, 40), 40);
    assert_eq!(scaled(1000, 1000), 40);
    assert_eq!(scaled(500, 1000), 20);
    assert_eq!(scaled(1, 1_000_000), 1);
    assert_eq!(scaled(0, 1000), 0);
    assert_eq!(scaled(u32::MAX, u32::MAX), 40);
}
