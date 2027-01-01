use super::{Colour, Scheme};
use pretty_assertions::assert_eq;

#[test]
fn a_scheme_is_found_by_its_name() {
    for scheme in Scheme::all() {
        assert_eq!(Scheme::named(scheme.name()), Some(scheme));
    }
    assert_eq!(Scheme::named("absent"), None);
}

#[test]
fn the_palettes_of_terminals_are_left_out() {
    for name in ["ansi", "base16", "base16-256"] {
        assert_eq!(Scheme::named(name), None);
    }
    assert!(Scheme::all().len() > 10);
}

/// The preferences name these as their defaults.
#[test]
fn there_is_a_scheme_for_each_appearance() {
    let scheme = |name| Scheme::named(name).expect("it exists");
    assert!(!scheme("GitHub").is_dark());
    assert!(scheme("OneHalfDark").is_dark());
    assert_eq!(scheme("GitHub").background(), Colour([255; 3]));
    assert_eq!(scheme("GitHub").foreground(), Colour([0x33; 3]));
}
