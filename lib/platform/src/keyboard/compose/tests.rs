use super::{Composed, Composer, IgnoreProblems};
use kbvm::{
    Keysym, syms,
    xkb::{Context, compose::ComposeTable},
};
use pretty_assertions::assert_eq;

const SEQUENCES: &str = r#"
<dead_acute> <e> : "é" eacute
<dead_circumflex> <dead_acute> <a> : "ấ"
<Multi_key> <less> <3> : "♥"
<Multi_key> <n> <n> : ntilde
"#;

fn table() -> ComposeTable {
    let context = Context::builder().build();
    let mut builder = context.compose_table_builder();
    builder.buffer(SEQUENCES);
    builder.build(IgnoreProblems).unwrap()
}

fn feed<const COUNT: usize>(keysyms: [Keysym; COUNT]) -> [Composed; COUNT] {
    let table = table();
    let mut composer = Composer::default();
    keysyms.map(|keysym| composer.feed_from(&table, keysym))
}

fn text(text: &str) -> Composed {
    Composed::Text(text.to_owned())
}

#[test]
fn a_sequence_writes_its_text_at_the_end() {
    assert_eq!(
        feed([syms::dead_acute, syms::e, syms::e]),
        [Composed::Swallowed, text("é"), Composed::Unchanged],
    );
    assert_eq!(
        feed([syms::dead_circumflex, syms::dead_acute, syms::a]),
        [Composed::Swallowed, Composed::Swallowed, text("ấ")],
    );
}

#[test]
fn a_sequence_without_text_writes_the_character_of_its_keysym() {
    let [.., last] = feed([syms::Multi_key, syms::n, syms::n]);
    assert_eq!(last, text("ñ"));
}

#[test]
fn a_modifier_leaves_the_sequence_alone() {
    assert_eq!(
        feed([syms::Multi_key, syms::Shift_L, syms::less, syms::_3]),
        [
            Composed::Swallowed,
            Composed::Unchanged,
            Composed::Swallowed,
            text("♥"),
        ],
    );
}

#[test]
fn a_key_that_fits_no_sequence_ends_it_and_writes_nothing() {
    assert_eq!(
        feed([syms::dead_acute, syms::x, syms::x]),
        [
            Composed::Swallowed,
            Composed::Swallowed,
            Composed::Unchanged
        ],
    );
}

#[test]
fn a_reset_forgets_the_sequence() {
    let table = table();
    let mut composer = Composer::default();
    composer.feed_from(&table, syms::dead_acute);
    composer.reset();
    assert_eq!(composer.feed_from(&table, syms::e), Composed::Unchanged);
}
