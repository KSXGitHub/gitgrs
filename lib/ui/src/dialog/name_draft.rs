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
    pub(crate) fn is_changed(&self) -> bool {
        let filled_in = self.filled_in.to_str_lossy();
        self.text != filled_in && self.text.trim() != filled_in
    }

    pub(crate) fn name(&self) -> BString {
        if self.is_changed() {
            self.text.trim().into()
        } else {
            self.filled_in.clone()
        }
    }
}

#[cfg(test)]
mod tests;
