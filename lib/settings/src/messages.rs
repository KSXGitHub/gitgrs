use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, num::NonZeroU32};

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

/// The messages of earlier commits, to be used again.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Messages {
    /// The newest first.
    #[serde(default, rename = "message")]
    list: VecDeque<Message>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Message {
    written: i64,
    text: String,
}

/// How much to remember.
#[derive(Clone, Copy, Debug)]
pub struct MessageLimits {
    /// How many messages, or `None` for all.
    pub count: Option<NonZeroU32>,
    pub days: u32,
}

impl Messages {
    /// Remember a message that was written at `now`, and forget what the limits exclude. The
    /// same text is remembered once.
    pub fn remember(&mut self, text: &str, now: i64, limits: MessageLimits) {
        self.list.retain(|message| message.text != text);
        let message = Message {
            written: now,
            text: text.to_owned(),
        };
        self.list.push_front(message);
        let oldest = now.saturating_sub(SECONDS_PER_DAY.saturating_mul(limits.days.into()));
        self.list.retain(|message| message.written >= oldest);
        if let Some(count) = limits.count {
            self.list.truncate(count.get() as usize);
        }
    }

    /// The newest first.
    #[must_use]
    pub fn texts(&self) -> Vec<String> {
        self.list
            .iter()
            .map(|message| message.text.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests;
