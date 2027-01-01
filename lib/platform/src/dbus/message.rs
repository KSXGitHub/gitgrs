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

/// The longest message that the specification allows.
const MOST_BYTES: usize = 128 * 1024 * 1024;

/// What a message with its serial but without its fields takes.
const FIXED_HEADER_BYTES: usize = 12;

// The codes of the header fields.
const PATH: u8 = 1;
const INTERFACE: u8 = 2;
const MEMBER: u8 = 3;
const ERROR_NAME: u8 = 4;
const REPLY_SERIAL: u8 = 5;
const DESTINATION: u8 = 6;
const SENDER: u8 = 7;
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

/// Which signal of which object.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Signal<'name> {
    /// The unique name of a connection, or the name of the bus itself.
    pub(crate) sender: &'name str,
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
    /// Who sent it. The bus fills this in, so that no program can pass for another.
    pub(crate) sender: String,
    pub(crate) path: String,
    pub(crate) interface: String,
    pub(crate) member: String,
    pub(crate) error_name: String,
    /// The serial of the call that this answers.
    pub(crate) reply_serial: Option<u32>,
    pub(crate) values: Vec<Value>,
}

/// The bytes do not follow the protocol, and neither will those after them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Malformed;

/// How many bytes a message takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Extent {
    order: ByteOrder,
    header: usize,
    pub(super) whole: usize,
}

impl Message {
    /// Whether this is the signal. Any program may send any other to this one, whatever this
    /// one has subscribed to.
    pub(crate) fn is(&self, signal: Signal<'_>) -> bool {
        self.kind == Kind::Signal
            && self.sender == signal.sender
            && self.path == signal.path
            && self.interface == signal.interface
            && self.member == signal.member
    }
}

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

impl Extent {
    /// Read the extent of the message that the input begins with. `Ok(None)` if the bytes
    /// that say so have yet to come.
    pub(super) fn of(input: &[u8]) -> Result<Option<Self>, Malformed> {
        let Some((body, fields, order)) = lengths(input)? else {
            return Ok(None);
        };
        let header = FIXED_HEADER_BYTES
            .checked_add(size_of::<u32>())
            .and_then(|length| length.checked_add(fields))
            .and_then(|length| length.checked_next_multiple_of(8));
        let whole = header.and_then(|header| header.checked_add(body));
        match (header, whole) {
            (Some(header), Some(whole)) if whole <= MOST_BYTES => Ok(Some(Self {
                order,
                header,
                whole,
            })),
            _ => Err(Malformed),
        }
    }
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

/// Read a whole message. `None` if it is of a kind or holds a value that nobody here reads.
pub(super) fn read_message(bytes: &[u8], extent: Extent) -> Option<Message> {
    let (header, body) = take_bytes(bytes, extent.header)?;
    let fields = Reader::new(header, extent.order).values("yyyyuua(yv)")?;
    let mut message = Message {
        kind: kind_of(header)?,
        sender: String::new(),
        path: String::new(),
        interface: String::new(),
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
            (INTERFACE, Value::Text(interface)) => message.interface.clone_from(interface),
            (MEMBER, Value::Text(member)) => message.member.clone_from(member),
            (ERROR_NAME, Value::Text(name)) => message.error_name.clone_from(name),
            (REPLY_SERIAL, Value::U32(serial)) => message.reply_serial = Some(*serial),
            (SENDER, Value::Text(sender)) => message.sender.clone_from(sender),
            (SIGNATURE, Value::Text(text)) => signature = text,
            _ => {}
        }
    }
    message.values = Reader::new(body, extent.order).values(signature)?;
    Some(message)
}

fn kind_of(header: &[u8]) -> Option<Kind> {
    let (_order, rest) = take_u8(header)?;
    let (kind, _) = take_u8(rest)?;
    Some(match kind {
        1 => Kind::Call,
        2 => Kind::Return,
        3 => Kind::Error,
        4 => Kind::Signal,
        _ => return None,
    })
}
