use super::NameDraft;
use pretty_assertions::assert_eq;

#[test]
fn a_name_keeps_its_bytes_until_it_is_changed() {
    let mut draft = NameDraft::from(&b"caf\xE9"[..]);
    assert_eq!(draft.text, "caf�");
    assert_eq!(draft.name(), b"caf\xE9"[..]);
    draft.text = " caf� ".to_owned();
    assert!(!draft.is_changed());
    draft.text = " coffee ".to_owned();
    assert!(draft.is_changed());
    assert_eq!(draft.name(), "coffee");
}

#[test]
fn a_name_keeps_its_spaces_until_it_is_changed() {
    let mut draft = NameDraft::from(" a ");
    assert!(!draft.is_changed());
    assert_eq!(draft.name(), " a ");
    draft.text = " ab ".to_owned();
    assert_eq!(draft.name(), "ab");
}
