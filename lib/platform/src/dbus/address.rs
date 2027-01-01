use crate::take::take_bytes;
use std::{
    io,
    os::{
        linux::net::SocketAddrExt,
        unix::{
            ffi::OsStringExt,
            net::{SocketAddr, UnixStream},
        },
    },
};

#[cfg(test)]
mod tests;

/// Where a bus listens.
#[derive(Clone, Debug, Eq, PartialEq)]
enum BusAddress {
    Path(Vec<u8>),
    Abstract(Vec<u8>),
}

impl BusAddress {
    fn connect(&self) -> io::Result<UnixStream> {
        let address = match self {
            Self::Path(path) => {
                SocketAddr::from_pathname(std::ffi::OsString::from_vec(path.clone()))
            }
            Self::Abstract(name) => SocketAddr::from_abstract_name(name),
        }?;
        UnixStream::connect_addr(&address)
    }
}

/// Connect to the first address of a list that can be reached.
pub(super) fn connect(addresses: &str) -> io::Result<UnixStream> {
    let mut failure = io::Error::new(io::ErrorKind::Unsupported, "no usable address");
    for address in addresses.split(';').filter_map(parse) {
        match address.connect() {
            Ok(stream) => return Ok(stream),
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

/// Parse an address such as `unix:path=/run/user/1000/bus,guid=0123`. `None` for a
/// transport other than a local socket.
fn parse(address: &str) -> Option<BusAddress> {
    address.strip_prefix("unix:")?.split(',').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        match key {
            "path" => unescape(value).map(BusAddress::Path),
            "abstract" => unescape(value).map(BusAddress::Abstract),
            _ => None,
        }
    })
}

/// Undo the `%20` form in which an address writes most bytes.
fn unescape(value: &str) -> Option<Vec<u8>> {
    let mut rest = value.as_bytes();
    let mut bytes = Vec::with_capacity(rest.len());
    while let Some((first, remainder)) = rest.split_first() {
        rest = remainder;
        if *first == b'%' {
            let (digits, remainder) = take_bytes(rest, 2)?;
            let digits = str::from_utf8(digits).ok()?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
            rest = remainder;
        } else {
            bytes.push(*first);
        }
    }
    Some(bytes)
}
