use gix::bstr::BString;

const LIMIT: usize = 1 << 20;
/// One byte more, to know that there is a rest.
const KEPT: usize = LIMIT + 1;
const REST_IS_MISSING: &[u8] = b"\nThe rest was left out because it is too long.\n";

/// What a server says while it works.
#[derive(Default)]
pub(super) struct Messages(BString);

impl Messages {
    pub(super) fn add(&mut self, text: &[u8]) {
        let space = KEPT.saturating_sub(self.0.len());
        self.0.extend(text.iter().take(space));
    }

    pub(super) fn finish(self) -> BString {
        let mut text = self.0;
        if text.len() > LIMIT {
            text.truncate(LIMIT);
            text.extend_from_slice(REST_IS_MISSING);
        }
        text
    }
}

#[cfg(test)]
mod tests;
