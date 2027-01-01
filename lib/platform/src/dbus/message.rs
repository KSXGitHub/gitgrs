use super::{
    Body,
    body::{align, length_of, write_array, write_signature, write_text, write_u32},
    value::{Reader, Value},
};
use crate::take::{ByteOrder, take_bytes, take_u8, take_u32};

#[cfg(test)]
mod tests;

/// The protocol version that every message names.
const VERSION: u8 = 1;

/// A longer message is no answer of a portal.
const MOST_BYTES: usize = 16 * 1024 * 1024;

/// What a message with its serial but without its fields takes.
const FIXED_HEADER_BYTES: usize = 12;

// The codes of the header fields.
const PATH: u8 = 1;
const INTERFACE: u8 = 2;
const MEMBER: u8 = 3;
const ERROR_NAME: u8 = 4;
const REPLY_SERIAL: u8 = 5;
const DESTINATION: u8 = 6;
const SIGNATURE: u8 = 8;
const FILES: u8 = 9;

/// Which method to call on which object.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Call<'name> {
    pub(crate) destination: &'name str,
    pub(crate) path: &'name str,
    pub(crate) interface: &'name str,
    pub(crate) member: &'name str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Call,
    Return,
    Error,
    Signal,
}

/// A message that has arrived.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Message {
    pub(crate) kind: Kind,
    pub(crate) path: String,
    pub(crate) member: String,
    pub(crate) error_name: String,
    /// The serial of the call that this answers.
    pub(crate) reply_serial: Option<u32>,
    pub(crate) values: Vec<Value>,
}

/// The bytes do not follow the protocol, and neither will those after them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Malformed;

impl Call<'_> {
    /// Write the message, which says that `files` files come with it.
    pub(super) fn encode(self, serial: u32, body: &Body, files: u32) -> Vec<u8> {
        let mut bytes = vec![b'l', 1, 0, VERSION];
        write_u32(&mut bytes, length_of(body.bytes().len()));
        write_u32(&mut bytes, serial);
        write_array(&mut bytes, 8, |bytes| {
            let texts = [
                (PATH, "o", self.path),
                (INTERFACE, "s", self.interface),
                (MEMBER, "s", self.member),
                (DESTINATION, "s", self.destination),
            ];
            for (code, kind, text) in texts {
                begin_field(bytes, code, kind);
                write_text(bytes, text);
            }
            if !body.signature().is_empty() {
                begin_field(bytes, SIGNATURE, "g");
                write_signature(bytes, body.signature());
            }
            if files > 0 {
                begin_field(bytes, FILES, "u");
                write_u32(bytes, files);
            }
        });
        align(&mut bytes, 8);
        bytes.extend(body.bytes());
        bytes
    }
}

fn begin_field(bytes: &mut Vec<u8>, code: u8, kind: &str) {
    align(bytes, 8);
    bytes.push(code);
    write_signature(bytes, kind);
}

/// Take one message off the bytes that have arrived. `Ok(None)` if the rest of it has
/// yet to come.
pub(super) fn take_message(input: &[u8]) -> Result<Option<(Message, &[u8])>, Malformed> {
    let Some((body_length, fields_length, order)) = lengths(input)? else {
        return Ok(None);
    };
    let header_length = FIXED_HEADER_BYTES
        .checked_add(size_of::<u32>())
        .and_then(|length| length.checked_add(fields_length))
        .and_then(|length| length.checked_next_multiple_of(8));
    let length = header_length.and_then(|length| length.checked_add(body_length));
    let (Some(header_length), Some(length)) = (header_length, length) else {
        return Err(Malformed);
    };
    if length > MOST_BYTES {
        return Err(Malformed);
    }
    let Some((message, rest)) = take_bytes(input, length) else {
        return Ok(None);
    };
    let (header, body) = take_bytes(message, header_length).ok_or(Malformed)?;
    let message = read_message(header, body, order).ok_or(Malformed)?;
    Ok(Some((message, rest)))
}

/// How long the body and the fields of the header are, once the bytes that say so are
/// here.
fn lengths(input: &[u8]) -> Result<Option<(usize, usize, ByteOrder)>, Malformed> {
    let order = match input.first() {
        None => return Ok(None),
        Some(b'l') => ByteOrder::Little,
        Some(b'B') => ByteOrder::Big,
        Some(_) => return Err(Malformed),
    };
    let lengths = || {
        let (_, rest) = take_bytes(input, 4)?;
        let (body, rest) = take_u32(rest, order)?;
        let (_serial, rest) = take_u32(rest, order)?;
        let (fields, _) = take_u32(rest, order)?;
        Some((
            usize::try_from(body).ok()?,
            usize::try_from(fields).ok()?,
            order,
        ))
    };
    Ok(lengths())
}

fn read_message(header: &[u8], body: &[u8], order: ByteOrder) -> Option<Message> {
    let (_order, rest) = take_u8(header)?;
    let (kind, _) = take_u8(rest)?;
    let kind = match kind {
        1 => Kind::Call,
        2 => Kind::Return,
        3 => Kind::Error,
        4 => Kind::Signal,
        _ => return None,
    };
    let fields = Reader::new(header, order).values("yyyyuua(yv)")?;
    let mut message = Message {
        kind,
        path: String::new(),
        member: String::new(),
        error_name: String::new(),
        reply_serial: None,
        values: Vec::new(),
    };
    let mut signature = "";
    for field in fields.last()?.members() {
        let [Value::Byte(code), value] = field.members() else {
            return None;
        };
        match (*code, value) {
            (PATH, Value::Text(path)) => message.path.clone_from(path),
            (MEMBER, Value::Text(member)) => message.member.clone_from(member),
            (ERROR_NAME, Value::Text(name)) => message.error_name.clone_from(name),
            (REPLY_SERIAL, Value::U32(serial)) => message.reply_serial = Some(*serial),
            (SIGNATURE, Value::Text(text)) => signature = text,
            _ => {}
        }
    }
    message.values = Reader::new(body, order).values(signature)?;
    Some(message)
}
