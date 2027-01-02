use crate::AskError;
use pretty_assertions::assert_eq;
use std::time::Duration;

#[test]
fn the_end_of_a_limit_is_said_in_minutes() {
    for (seconds, expected) in [
        (None, "Try again later."),
        (Some(0), "Try again in a minute."),
        (Some(60), "Try again in a minute."),
        (Some(61), "Try again in 2 minutes."),
        (Some(3600), "Try again in 60 minutes."),
    ] {
        let wait = seconds.map(Duration::from_secs);
        let text = AskError::Limited { wait }.to_string();
        let start = "The server takes no more questions for now. ";
        assert_eq!(text.strip_prefix(start), Some(expected));
    }
}
