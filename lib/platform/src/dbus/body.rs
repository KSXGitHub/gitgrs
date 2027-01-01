use crate::take::padding;

/// The arguments of a call as they travel, in little-endian order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Body {
    signature: String,
    bytes: Vec<u8>,
}

impl Body {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(super) fn signature(&self) -> &str {
        &self.signature
    }

    pub(super) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn text(mut self, text: &str) -> Self {
        self.signature.push('s');
        write_text(&mut self.bytes, text);
        self
    }

    pub(crate) fn texts(mut self, texts: &[&str]) -> Self {
        self.signature.push_str("as");
        write_array(&mut self.bytes, 4, |bytes| {
            for text in texts {
                write_text(bytes, text);
            }
        });
        self
    }

    #[cfg(test)]
    pub(crate) fn number(mut self, number: u32) -> Self {
        self.signature.push('u');
        write_u32(&mut self.bytes, number);
        self
    }

    /// A text that is not UTF-8.
    #[cfg(test)]
    pub(crate) fn broken_text(mut self) -> Self {
        self.signature.push('s');
        write_u32(&mut self.bytes, 1);
        self.bytes.extend([0xff, 0]);
        self
    }

    #[cfg(test)]
    pub(crate) fn variant_number(mut self, number: u32) -> Self {
        self.signature.push('v');
        write_signature(&mut self.bytes, "u");
        write_u32(&mut self.bytes, number);
        self
    }

    #[cfg(test)]
    pub(crate) fn variant_text(mut self, text: &str) -> Self {
        self.signature.push('v');
        write_signature(&mut self.bytes, "s");
        write_text(&mut self.bytes, text);
        self
    }

    /// The first file that is sent along.
    pub(crate) fn file(mut self) -> Self {
        self.signature.push('h');
        write_u32(&mut self.bytes, 0);
        self
    }

    /// A dictionary whose values are texts of any type.
    pub(crate) fn options(mut self, options: &[(&str, &str)]) -> Self {
        self.signature.push_str("a{sv}");
        write_array(&mut self.bytes, 8, |bytes| {
            for (key, value) in options {
                align(bytes, 8);
                write_text(bytes, key);
                write_signature(bytes, "s");
                write_text(bytes, value);
            }
        });
        self
    }
}

pub(super) fn align(bytes: &mut Vec<u8>, alignment: usize) {
    let length = bytes.len().saturating_add(padding(bytes.len(), alignment));
    bytes.resize(length, 0);
}

pub(super) fn write_u32(bytes: &mut Vec<u8>, number: u32) {
    align(bytes, 4);
    bytes.extend(number.to_le_bytes());
}

pub(super) fn write_text(bytes: &mut Vec<u8>, text: &str) {
    write_u32(bytes, length_of(text.len()));
    bytes.extend(text.as_bytes());
    bytes.push(0);
}

pub(super) fn write_signature(bytes: &mut Vec<u8>, signature: &str) {
    bytes.push(u8::try_from(signature.len()).unwrap_or(u8::MAX));
    bytes.extend(signature.as_bytes());
    bytes.push(0);
}

/// Write the elements and, before them, how many bytes they take. The padding before
/// the first element does not count.
pub(super) fn write_array(
    bytes: &mut Vec<u8>,
    alignment: usize,
    write_elements: impl FnOnce(&mut Vec<u8>),
) {
    write_u32(bytes, 0);
    let after_length = bytes.len();
    align(bytes, alignment);
    let start = bytes.len();
    write_elements(bytes);
    let length = length_of(bytes.len().saturating_sub(start));
    let before_length = after_length.saturating_sub(4);
    for (place, byte) in bytes
        .iter_mut()
        .skip(before_length)
        .zip(length.to_le_bytes())
    {
        *place = byte;
    }
}

/// A bus refuses a message long before its length stops fitting.
pub(super) fn length_of(bytes: usize) -> u32 {
    u32::try_from(bytes).unwrap_or(u32::MAX)
}
