use super::Order;
use crate::{bidi::Base, text::cells::Column};
use gitgrs_settings::TabWidth;
use pretty_assertions::assert_eq;

const TAB: TabWidth = TabWidth::new(4);

fn order(text: &str, base: Base) -> Order {
    Order::new(text, 0..text.len(), TAB, base).expect("it is another one")
}

/// What is drawn from left to right.
fn seen(text: &str, order: &Order) -> String {
    let cells = order.cells().iter();
    cells
        .map(|placed| text.get(placed.cell.start..placed.cell.end).unwrap())
        .collect()
}

#[test]
fn a_line_without_such_letters_has_no_order_of_its_own() {
    for text in ["", "abc", "a \u{202e}b", "漢字"] {
        assert!(Order::new(text, 0..text.len(), TAB, Base::Left).is_none());
    }
    let long = "ש".repeat(super::LONGEST);
    assert!(Order::new(&long, 0..long.len(), TAB, Base::Left).is_none());
}

#[test]
fn a_line_of_code_begins_at_the_left_and_a_sentence_where_its_first_letter_is() {
    let text = "שלום, abc";
    assert_eq!(seen(text, &order(text, Base::Left)), "םולש, abc");
    assert_eq!(seen(text, &order(text, Base::FirstLetter)), "abc ,םולש");
}

/// A tab ends a part, so that what comes after it stays in its column.
#[test]
fn a_tab_keeps_its_place() {
    let text = "שם\tעולם";
    let order = order(text, Base::Left);
    assert_eq!(seen(text, &order), "םש\tםלוע");
    assert_eq!(order.columns_of(&(5..13)), [Column(4)..Column(8)]);
}

#[test]
fn a_control_character_stays_between_its_neighbours() {
    let text = "a שם\u{202e}עב";
    assert_eq!(seen(text, &order(text, Base::Left)), "a בע\u{202e}םש");
}

#[test]
fn a_part_can_be_in_two_places() {
    let text = "ab שלום";
    let order = order(text, Base::Left);
    let end_of_word = text.len() - "ום".len();
    // The last letter before the word, and its first two.
    let columns = order.columns_of(&(1..end_of_word));
    assert_eq!(columns, [Column(1)..Column(3), Column(5)..Column(7)]);
}

#[test]
fn a_place_on_screen_leads_to_the_letter_there() {
    let text = "ab שלום";
    let order = order(text, Base::Left);
    for (place, expected) in [(0.2, 0.2), (2.5, 2.5), (3.25, 6.75), (6.75, 3.25)] {
        assert!((order.unordered(place) - expected).abs() < 0.02, "{place}");
    }
    assert!(order.unordered(50.0) > 7.0);
}

#[test]
fn a_part_of_a_wrapped_line_keeps_the_direction_of_the_line() {
    let text = "שלום abc, def";
    let rest = text.find("abc").expect("it is there");
    let order = Order::new(text, rest..text.len(), TAB, Base::FirstLetter).expect("it is ordered");
    assert_eq!(seen("abc, def", &order), "abc, def");
    let start = Order::new(text, 0..rest, TAB, Base::FirstLetter).expect("it is ordered");
    let first = start.cells().first().expect("there are cells");
    assert!(
        first.is_rtl && first.cell.start > 0,
        "the space at the end is not in front",
    );
}
