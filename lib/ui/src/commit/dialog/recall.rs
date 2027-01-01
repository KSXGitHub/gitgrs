/// The messages of earlier commits, to step through.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Recall {
    /// The newest first.
    messages: Vec<String>,
    /// Which of them is shown. Nothing for what the user is writing.
    shown: Option<usize>,
    /// What the user was writing.
    unsaved: String,
}

impl Recall {
    pub(super) fn new(messages: Vec<String>) -> Self {
        Self {
            messages,
            ..Self::default()
        }
    }

    fn older_index(&self) -> usize {
        self.shown.map(|shown| shown.saturating_add(1)).unwrap_or(0)
    }

    pub(super) fn has_older(&self) -> bool {
        self.older_index() < self.messages.len()
    }

    pub(super) fn has_newer(&self) -> bool {
        self.shown.is_some()
    }

    pub(super) fn show_older(&mut self, text: &mut String) {
        let index = self.older_index();
        let Some(message) = self.messages.get(index) else {
            return;
        };
        if self.shown.is_none() {
            self.unsaved.clone_from(text);
        }
        text.clone_from(message);
        self.shown = Some(index);
    }

    pub(super) fn show_newer(&mut self, text: &mut String) {
        let Some(shown) = self.shown else {
            return;
        };
        self.shown = shown.checked_sub(1);
        let message = self.shown.and_then(|index| self.messages.get(index));
        text.clone_from(message.unwrap_or(&self.unsaved));
    }
}

#[cfg(test)]
mod tests;
