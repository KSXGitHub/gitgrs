use super::cut;
use pretty_assertions::assert_eq;

#[test]
fn every_byte_is_in_one_part() {
    let parts = cut(10, &[2..4, 9..10]);
    assert_eq!(
        parts,
        [(0..2, false), (2..4, true), (4..9, false), (9..10, true)],
    );
    assert_eq!(cut(0, &[]), []);
}
