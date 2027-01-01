//! A client of D-Bus that is large enough to talk to the desktop portal.
//! <https://dbus.freedesktop.org/doc/dbus-specification.html>

#[cfg(test)]
pub(crate) mod fake;

pub(crate) use body::Body;
pub(crate) use connection::{Connection, NAME_OWNER_CHANGED, Wait};
pub(crate) use message::{Call, Kind, Message, Signal};
pub(crate) use value::Value;

mod address;
mod body;
mod connection;
mod message;
mod value;
