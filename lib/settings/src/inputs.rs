use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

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
        *inputs = latest_inputs(inputs.iter().map(String::as_str).chain([input]));
    }
}

/// The newest of the inputs, each of them once, where the last one is the newest.
pub fn latest_inputs<'text>(inputs: impl DoubleEndedIterator<Item = &'text str>) -> Vec<String> {
    let mut known = HashSet::new();
    let newest = inputs.rev().filter(|input| known.insert(*input));
    let mut latest: Vec<_> = newest.take(LIMIT).map(str::to_owned).collect();
    latest.reverse();
    latest
}

#[cfg(test)]
mod tests;
