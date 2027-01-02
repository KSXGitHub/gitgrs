use crate::take::{ByteOrder, padding, take_bytes, take_u8, take_u32};

#[cfg(test)]
mod tests;

/// Deeper nesting than this is an attack on the stack.
const DEEPEST: u8 = 32;

/// An argument of a message.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Byte(u8),
    Boolean(bool),
    U32(u32),
    I32(i32),
    /// A string, an object path or a signature.
    Text(String),
    Array(Vec<Value>),
    /// A structure or an entry of a dictionary.
    Structure(Vec<Value>),
    /// A number of a type that nobody here reads.
    OtherNumber,
}

/// Reads values from a message, whose alignment counts from its start.
#[derive(Clone, Copy, Debug)]
pub(super) struct Reader<'bytes> {
    whole: usize,
    rest: &'bytes [u8],
    order: ByteOrder,
}

impl<'bytes> Reader<'bytes> {
    pub(super) fn new(bytes: &'bytes [u8], order: ByteOrder) -> Self {
        Self {
            whole: bytes.len(),
            rest: bytes,
            order,
        }
    }

    fn position(&self) -> usize {
        self.whole.saturating_sub(self.rest.len())
    }

    fn bytes(&mut self, count: usize) -> Option<&'bytes [u8]> {
        let (bytes, rest) = take_bytes(self.rest, count)?;
        self.rest = rest;
        Some(bytes)
    }

    pub(super) fn align(&mut self, alignment: usize) -> Option<()> {
        self.bytes(padding(self.position(), alignment)).map(drop)
    }

    pub(super) fn u32(&mut self) -> Option<u32> {
        self.align(4)?;
        let (number, rest) = take_u32(self.rest, self.order)?;
        self.rest = rest;
        Some(number)
    }

    fn length(&mut self) -> Option<usize> {
        usize::try_from(self.u32()?).ok()
    }

    fn text(&mut self, length: usize) -> Option<String> {
        let text = str::from_utf8(self.bytes(length)?).ok()?;
        self.bytes(1)?;
        Some(text.to_owned())
    }

    fn byte(&mut self) -> Option<u8> {
        let (byte, rest) = take_u8(self.rest)?;
        self.rest = rest;
        Some(byte)
    }

    fn signature(&mut self) -> Option<String> {
        let length = self.byte()?;
        self.text(length.into())
    }

    /// Read one value for each type of a signature.
    pub(super) fn values(&mut self, signature: &str) -> Option<Vec<Value>> {
        self.nested_values(signature.as_bytes(), 0)
    }

    fn nested_values(&mut self, mut signature: &[u8], depth: u8) -> Option<Vec<Value>> {
        let mut values = Vec::new();
        while !signature.is_empty() {
            let (kind, rest) = take_type(signature)?;
            values.push(self.value(kind, depth)?);
            signature = rest;
        }
        Some(values)
    }

    fn value(&mut self, kind: &[u8], depth: u8) -> Option<Value> {
        let depth = depth.checked_add(1).filter(|depth| *depth <= DEEPEST)?;
        let (code, inner) = kind.split_first()?;
        Some(match code {
            b'y' => Value::Byte(self.byte()?),
            b'b' => Value::Boolean(self.u32()? != 0),
            b'u' => Value::U32(self.u32()?),
            b'i' => Value::I32(self.u32()?.cast_signed()),
            b's' | b'o' => {
                let length = self.length()?;
                Value::Text(self.text(length)?)
            }
            b'g' => Value::Text(self.signature()?),
            b'v' => {
                let signature = self.signature()?;
                let (kind, rest) = take_type(signature.as_bytes())?;
                return self.value(kind, depth).filter(|_| rest.is_empty());
            }
            b'a' => Value::Array(self.array(inner, depth)?),
            b'(' | b'{' => {
                self.align(8)?;
                // A structure without members takes no bytes, so that an array of them
                // would never end.
                let (_, inner) = inner.split_last().filter(|(_, inner)| !inner.is_empty())?;
                Value::Structure(self.nested_values(inner, depth)?)
            }
            _ => {
                let size = alignment(*code)?;
                self.align(size)?;
                self.bytes(size)?;
                Value::OtherNumber
            }
        })
    }

    fn array(&mut self, element: &[u8], depth: u8) -> Option<Vec<Value>> {
        let length = self.length()?;
        self.align(alignment(*element.first()?)?)?;
        let end = self.position().checked_add(length)?;
        let mut values = Vec::new();
        while self.position() < end {
            values.push(self.value(element, depth)?);
        }
        (self.position() == end).then_some(values)
    }
}

/// The alignment of a type, which for a number is also its size.
fn alignment(code: u8) -> Option<usize> {
    Some(match code {
        b'y' | b'g' | b'v' => 1,
        b'n' | b'q' => 2,
        b'b' | b'i' | b'u' | b'h' | b's' | b'o' | b'a' => 4,
        b'x' | b't' | b'd' | b'(' | b'{' => 8,
        _ => return None,
    })
}

/// Take one complete type off a signature, such as `a{sv}` off `a{sv}u`.
fn take_type(signature: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut length = 0_usize;
    let mut open = 0_usize;
    for code in signature {
        length = length.checked_add(1)?;
        match code {
            b'a' => continue,
            b'(' | b'{' => open = open.checked_add(1)?,
            b')' | b'}' => open = open.checked_sub(1)?,
            _ => {}
        }
        if open == 0 {
            return take_bytes(signature, length);
        }
    }
    None
}

impl Value {
    pub(crate) fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The elements of an array or the members of a structure.
    pub(crate) fn members(&self) -> &[Self] {
        match self {
            Self::Array(members) | Self::Structure(members) => members,
            _ => &[],
        }
    }
}
