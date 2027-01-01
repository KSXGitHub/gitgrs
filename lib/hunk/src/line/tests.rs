use super::{Line, LineRange};
use pretty_assertions::assert_eq;

#[test]
fn a_range_holds_its_first_line_and_not_its_end() {
    let range = LineRange::from(2..4);
    let held: Vec<_> = (0..6).filter(|line| range.contains(Line(*line))).collect();
    assert_eq!(held, [2, 3]);
    assert_eq!(range.iter().collect::<Vec<_>>(), [Line(2), Line(3)]);
}

#[test]
fn a_range_without_lines_is_empty() {
    assert!(LineRange::from(2..2).is_empty());
    assert!(!LineRange::from(2..3).is_empty());
}
