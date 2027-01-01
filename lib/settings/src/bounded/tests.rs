use super::Bounded;
use pretty_assertions::assert_eq;

#[test]
fn a_number_is_moved_to_the_nearest_bound() {
    for (number, expected) in [(0, 3), (3, 3), (4, 4), (5, 5), (6, 5)] {
        assert_eq!(Bounded::<3, 5>::new(number).get(), expected, "{number}");
    }
}
