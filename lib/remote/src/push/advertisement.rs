use crate::{RemoteError, RemoteResult};
use gitgrs_git::RefName;
use gix::{
    ObjectId,
    bstr::{BStr, BString, ByteSlice},
    hash::Kind,
};
use gix_transport::{
    Service,
    client::{
        Capabilities,
        blocking_io::{ReadlineBufRead, SetServiceResponse, Transport},
    },
    packetline::PacketLineRef,
};
use std::collections::BTreeMap;

/// What a server says about itself before it takes commands.
#[derive(Debug)]
pub(super) struct Advertisement {
    capabilities: Capabilities,
    refs: BTreeMap<BString, ObjectId>,
    /// What the server has besides its own refs, such as those of a repository
    /// that it shares objects with.
    others: Vec<ObjectId>,
}

impl Advertisement {
    pub(super) fn read(transport: &mut dyn Transport, hash: Kind) -> RemoteResult<Self> {
        let SetServiceResponse {
            capabilities, refs, ..
        } = transport
            .handshake(Service::ReceivePack, &[])
            .map_err(gix::Error::from)?;
        let theirs = capabilities
            .capability("object-format")
            .and_then(|format| Some(format.value()?.to_owned()))
            .unwrap_or_else(|| "sha1".into());
        let mut advertisement = Self {
            capabilities,
            refs: BTreeMap::new(),
            others: Vec::new(),
        };
        if theirs != hash.to_string() {
            return Err(RemoteError::Protocol {
                reason: format!("it has {theirs} object ids, and this repository has {hash} ones"),
            });
        }
        if let Some(mut lines) = refs {
            advertisement.read_refs(&mut *lines)?;
        }
        Ok(advertisement)
    }

    fn read_refs(&mut self, lines: &mut dyn ReadlineBufRead) -> RemoteResult<()> {
        while let Some(line) = lines.readline() {
            let line = line
                .map_err(gix::Error::from_error)?
                .map_err(|error| error.to_string())
                .map_err(broken)?;
            if let PacketLineRef::Data(line) = line {
                self.add(line.as_bstr())?;
            }
        }
        Ok(())
    }

    fn add(&mut self, line: &BStr) -> RemoteResult<()> {
        match parse_line(line) {
            Some(Advertised::Ref { name, id }) => {
                self.refs.insert(name.to_owned(), id);
            }
            Some(Advertised::Other(id)) => self.others.push(id),
            Some(Advertised::Nothing) => {}
            None => {
                let line = take_until_capabilities(line).as_bstr();
                return Err(broken(format!("“{line}” does not name a ref")));
            }
        }
        Ok(())
    }

    /// What a ref of the server points at.
    pub(super) fn target(&self, name: &RefName) -> Option<ObjectId> {
        self.refs.get(name.as_bstr()).copied()
    }

    /// Objects that the server has, along with everything that they need.
    pub(super) fn known_objects(&self) -> Vec<ObjectId> {
        self.refs.values().chain(&self.others).copied().collect()
    }

    pub(super) fn supports(&self, capability: &str) -> bool {
        self.capabilities.contains(capability)
    }
}

fn broken(reason: String) -> RemoteError {
    RemoteError::Protocol { reason }
}

/// One line of an advertisement.
#[derive(Debug, Eq, PartialEq)]
enum Advertised<'a> {
    Ref {
        name: &'a BStr,
        id: ObjectId,
    },
    Other(ObjectId),
    /// A line that stands in for the refs of an empty repository, or that tells
    /// where the history of a shallow one ends.
    Nothing,
}

fn parse_line(line: &BStr) -> Option<Advertised<'_>> {
    let line = take_until_capabilities(line);
    if line.starts_with(b"shallow ") {
        return Some(Advertised::Nothing);
    }
    let (id, name) = take_id(line)?;
    match name {
        b"" => None,
        b".have" => Some(Advertised::Other(id)),
        b"capabilities^{}" => Some(Advertised::Nothing),
        name => Some(Advertised::Ref {
            name: name.as_bstr(),
            id,
        }),
    }
}

/// The first line has the capabilities after a zero byte.
fn take_until_capabilities(line: &[u8]) -> &[u8] {
    let (line, _) = line.split_once_str(b"\0").unwrap_or((line, b""));
    line.strip_suffix(b"\n").unwrap_or(line)
}

fn take_id(line: &[u8]) -> Option<(ObjectId, &[u8])> {
    let (id, rest) = line.split_once_str(b" ")?;
    Some((ObjectId::from_hex(id).ok()?, rest))
}

#[cfg(test)]
mod tests;
