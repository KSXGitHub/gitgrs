use crate::clipboard::TextTarget;
use std::{cell::OnceCell, sync::Arc};

#[cfg(test)]
mod tests;

/// A text of this window that other programs may ask for.
pub(crate) struct OwnText {
    text: Arc<str>,
    latin1: OnceCell<Arc<[u8]>>,
}

impl OwnText {
    pub(crate) fn as_str(&self) -> &str {
        &self.text
    }

    /// The text in the form of a target. All who ask for it share the bytes.
    pub(crate) fn bytes(&self, target: TextTarget) -> Arc<[u8]> {
        let encode = || target.encode(&self.text);
        match target {
            TextTarget::Latin1 => Arc::clone(self.latin1.get_or_init(encode)),
            _ => encode(),
        }
    }
}

impl From<String> for OwnText {
    fn from(text: String) -> Self {
        Self {
            text: text.into(),
            latin1: OnceCell::new(),
        }
    }
}
