use super::{Preedit, PreeditChange};
use pretty_assertions::assert_eq;

fn after<const COUNT: usize>(changes: [PreeditChange<'_>; COUNT]) -> Preedit {
    let mut preedit = Preedit::default();
    for change in changes {
        preedit.apply(change);
    }
    preedit
}

fn change(first: i32, length: i32, text: &str, caret: i32) -> PreeditChange<'_> {
    PreeditChange {
        first,
        length,
        text,
        caret,
    }
}

#[test]
fn text_is_replaced_by_characters_rather_than_bytes() {
    let preedit = after([change(0, 0, "tiêng", 5), change(2, 1, "ế", 3)]);
    assert_eq!(preedit.text(), "tiếng");
    assert_eq!(preedit.caret(), 3..3);
}

#[test]
fn an_empty_text_deletes_the_characters() {
    let preedit = after([change(0, 0, "abcd", 4), change(1, 2, "", 1)]);
    assert_eq!(preedit.text(), "ad");
    assert_eq!(
        after([change(0, 0, "ab", 2), change(0, 2, "", 0)]).text(),
        "",
    );
}

#[test]
fn a_change_that_does_not_fit_is_cut_short() {
    let preedit = after([change(0, 0, "ab", 9), change(1, 9, "x", -4)]);
    assert_eq!(preedit.text(), "ax");
    assert_eq!(preedit.caret(), 0..0);
    assert_eq!(after([change(-3, -1, "é", 9)]).caret(), 1..1);
    assert_eq!(after([change(7, 1, "z", 1)]).text(), "z");
}
