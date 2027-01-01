use super::file_name;
use pretty_assertions::assert_eq;

#[test]
fn only_letters_digits_and_dashes_are_left() {
    let name = file_name("fix(ui): don't crash, please");
    assert_eq!(name, "0001-fixui-dont-crash-please.patch");
    assert_eq!(file_name("sửa lỗi_1 - ../x"), "0001-sửa-lỗi_1---x.patch");
}

#[test]
fn a_long_subject_still_makes_a_valid_name() {
    let name = file_name(&"ế".repeat(500));
    assert!((200..=255).contains(&name.len()), "{}", name.len());
}
