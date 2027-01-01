use super::NameDraft;
use pretty_assertions::assert_eq;

#[test]
fn a_name_keeps_its_bytes_until_it_is_changed() {
    let mut draft = NameDraft::from(&b"caf\xE9"[..]);
    assert_eq!(draft.text, "caf�");
    assert_eq!(draft.name(), b"caf\xE9"[..]);
    draft.text = " coffee ".to_owned();
    assert_eq!(draft.name(), "coffee");
}
