use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many inputs of one action are remembered.
const LIMIT: usize = 1000;

/// What the user has entered for the custom actions, to be used again.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Inputs(BTreeMap<String, Vec<String>>);

impl Inputs {
    /// Those for an action, the newest last.
    #[must_use]
    pub fn of(&self, action: &str) -> &[String] {
        self.0.get(action).map(Vec::as_slice).unwrap_or_default()
    }

    /// Remember an input. The same one is remembered once.
    pub fn remember(&mut self, action: String, input: &str) {
        let inputs = self.0.entry(action).or_default();
        remember_input(inputs, input);
    }
}

/// Add an input behind the earlier ones, without an older copy of it, and forget the oldest
/// of too many.
pub fn remember_input(inputs: &mut Vec<String>, input: &str) {
    inputs.retain(|known| known != input);
    inputs.push(input.to_owned());
    let excess = inputs.len().saturating_sub(LIMIT);
    inputs.drain(..excess);
}

#[cfg(test)]
mod tests;
