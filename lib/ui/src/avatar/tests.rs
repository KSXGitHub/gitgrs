use super::initials;
use pretty_assertions::assert_eq;

#[test]
fn initials_are_those_of_the_first_and_the_last_name() {
    assert_eq!(initials("Ada King Lovelace"), "AL");
    assert_eq!(initials("khải"), "K");
    assert_eq!(initials("(bot) ß"), "BSS");
    assert_eq!(initials("  "), "");
}
