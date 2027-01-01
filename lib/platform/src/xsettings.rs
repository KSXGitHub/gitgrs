//! The settings that a desktop publishes through the XSETTINGS protocol.
//! <https://specifications.freedesktop.org/xsettings-spec/latest/>

use crate::take::{ByteOrder, padding, take_bytes, take_u8, take_u16, take_u32};
use std::collections::HashMap;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Setting {
    Integer(i32),
    Text(String),
    Color,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct XSettings {
    pub(crate) values: HashMap<String, Setting>,
}

impl XSettings {
    /// Read the property that a settings manager keeps on its window.
    pub(crate) fn parse(property: &[u8]) -> Option<Self> {
        let (order, rest) = take_byte_order(property)?;
        let (_serial, rest) = take_u32(rest, order)?;
        let (count, mut rest) = take_u32(rest, order)?;
        let mut values = HashMap::new();
        for _ in 0..count {
            let (name, setting, remainder) = take_setting(rest, order)?;
            values.insert(name, setting);
            rest = remainder;
        }
        Some(Self { values })
    }

    pub(crate) fn integer(&self, name: &str) -> Option<i32> {
        match self.values.get(name)? {
            Setting::Integer(number) => Some(*number),
            _ => None,
        }
    }

    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        match self.values.get(name)? {
            Setting::Text(text) => Some(text),
            _ => None,
        }
    }
}

fn take_byte_order(input: &[u8]) -> Option<(ByteOrder, &[u8])> {
    let (order, rest) = take_u8(input)?;
    let (_unused, rest) = take_bytes(rest, 3)?;
    let order = match order {
        0 => ByteOrder::Little,
        1 => ByteOrder::Big,
        _ => return None,
    };
    Some((order, rest))
}

fn take_setting(input: &[u8], order: ByteOrder) -> Option<(String, Setting, &[u8])> {
    let (kind, rest) = take_u8(input)?;
    let (_unused, rest) = take_u8(rest)?;
    let (length, rest) = take_u16(rest, order)?;
    let (name, rest) = take_padded_text(rest, usize::from(length))?;
    let (_serial, rest) = take_u32(rest, order)?;
    let (setting, rest) = match kind {
        0 => {
            let (number, rest) = take_u32(rest, order)?;
            (Setting::Integer(number.cast_signed()), rest)
        }
        1 => {
            let (length, rest) = take_u32(rest, order)?;
            let (text, rest) = take_padded_text(rest, usize::try_from(length).ok()?)?;
            (Setting::Text(text), rest)
        }
        2 => {
            let (_color, rest) = take_bytes(rest, 8)?;
            (Setting::Color, rest)
        }
        _ => return None,
    };
    Some((name, setting, rest))
}

fn take_padded_text(input: &[u8], length: usize) -> Option<(String, &[u8])> {
    let (text, rest) = take_bytes(input, length)?;
    let (_padding, rest) = take_bytes(rest, padding(length, 4))?;
    Some((String::from_utf8_lossy(text).into_owned(), rest))
}
