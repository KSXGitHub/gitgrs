use super::{MessageLimits, Messages, SECONDS_PER_DAY};
use pretty_assertions::assert_eq;
use std::num::NonZeroU32;

const LIMITS: MessageLimits = MessageLimits {
    count: NonZeroU32::new(3),
    days: 2,
};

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
fn every_message_is_remembered_without_a_limit() {
    let limits = MessageLimits {
        count: None,
        ..LIMITS
    };
    let mut messages = Messages::default();
    for number in 0..200 {
        messages.remember(&number.to_string(), 0, limits);
    }
    assert_eq!(messages.texts().len(), 200);
}
