use super::natural;
use pretty_assertions::assert_eq;

#[test]
fn numbers_in_names_are_compared_as_numbers() {
    let mut names = [
        "a10",
        "A2",
        "b",
        "a",
        "a2b",
        "a02",
        "a100000000000000000000",
        "1",
    ];
    names.sort_by(|left, right| natural(left.as_bytes(), right.as_bytes()));
    let expected = [
        "1",
        "a",
        "A2",
        "a02",
        "a2b",
        "a10",
        "a100000000000000000000",
        "b",
    ];
    assert_eq!(names, expected);
}
