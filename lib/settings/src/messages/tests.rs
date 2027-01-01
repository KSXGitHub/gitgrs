use super::{MessageLimits, Messages, SECONDS_PER_DAY};
use pretty_assertions::assert_eq;

const LIMITS: MessageLimits = MessageLimits { count: 3, days: 2 };

#[test]
fn a_message_is_remembered_once_and_newest_first() {
    let mut messages = Messages::default();
    for (now, text) in ["a", "b", "a", "c", "d"].into_iter().enumerate() {
        messages.remember(text, now as i64, LIMITS);
    }
    assert_eq!(messages.texts(), ["d", "c", "a"]);
}

#[test]
fn an_old_message_is_forgotten() {
    let mut messages = Messages::default();
    messages.remember("old", 0, LIMITS);
    messages.remember("edge", 1, LIMITS);
    messages.remember("new", 1 + 2 * SECONDS_PER_DAY, LIMITS);
    assert_eq!(messages.texts(), ["new", "edge"]);
}

#[test]
fn nothing_is_remembered_without_room() {
    let mut messages = Messages::default();
    messages.remember("a", 0, MessageLimits { count: 0, days: 1 });
    assert_eq!(messages.texts(), [""; 0]);
}
