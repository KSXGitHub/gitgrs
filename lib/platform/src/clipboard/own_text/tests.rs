use super::OwnText;
use crate::clipboard::TextTarget;
use std::sync::Arc;

/// A program can ask for a large text again and again.
#[test]
fn everyone_who_asks_for_a_form_gets_the_same_bytes() {
    let text = OwnText::from("naïve".to_owned());
    for target in TextTarget::BEST_FIRST {
        let [first, second] = [text.bytes(target), text.bytes(target)];
        assert!(Arc::ptr_eq(&first, &second), "{target:?}");
    }
    assert_eq!(*text.bytes(TextTarget::Latin1), *b"na\xefve");
    assert_eq!(*text.bytes(TextTarget::PlainText), *"naïve".as_bytes());
}
