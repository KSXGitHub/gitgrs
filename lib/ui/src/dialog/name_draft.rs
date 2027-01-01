use bstr::{BString, ByteSlice};

/// A name in a text field.
///
/// A text field holds no bytes that are not UTF-8. The name keeps them for as long as it reads as
/// it was filled in.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct NameDraft {
    /// What the field shows.
    pub(crate) text: String,
    filled_in: BString,
}

impl<Name: Into<BString>> From<Name> for NameDraft {
    fn from(name: Name) -> Self {
        let filled_in = name.into();
        Self {
            text: filled_in.to_str_lossy().into_owned(),
            filled_in,
        }
    }
}

impl NameDraft {
    pub(crate) fn name(&self) -> BString {
        let text = self.text.trim();
        if text == self.filled_in.to_str_lossy() {
            self.filled_in.clone()
        } else {
            text.into()
        }
    }
}

#[cfg(test)]
mod tests;
