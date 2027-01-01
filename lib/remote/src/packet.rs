use crate::{RemoteError, RemoteResult};
use gix::bstr::{BString, ByteSlice};
use gix_transport::packetline::{
    Channel, PacketLineRef,
    blocking_io::{
        StreamingPeekableIter,
        encode::{band_to_write, flush_to_write, text_to_write},
    },
};
use std::io::{self, Read, Write};

/// The client of a local repository hung up, which it does when it fails itself.
pub(crate) fn closed(source: io::Error) -> RemoteError {
    RemoteError::Connection {
        address: "the local repository".to_owned(),
        source,
    }
}

/// Write one line of the git protocol, with the line end that it is sent with.
pub(crate) fn write_line(output: &mut impl Write, line: impl AsRef<[u8]>) -> RemoteResult<()> {
    text_to_write(line.as_ref(), output)
        .map(drop)
        .map_err(closed)
}

pub(crate) fn end_message(output: &mut impl Write) -> RemoteResult<()> {
    flush_to_write(&mut *output)
        .and_then(|_| output.flush())
        .map_err(closed)
}

/// The lines of a message, without the line ends. Nothing when the client is done.
pub(crate) fn read_message(
    lines: &mut StreamingPeekableIter<impl Read>,
) -> RemoteResult<Option<Vec<BString>>> {
    lines.reset();
    let mut message = Vec::new();
    while let Some(line) = lines.read_line() {
        let line = match line {
            Ok(line) => line.map_err(|error| RemoteError::Protocol {
                reason: error.to_string(),
            })?,
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(error) => return Err(closed(error)),
        };
        if let PacketLineRef::Data(data) = line {
            message.push(BString::from(data.trim_end_with(|end| end == '\n')));
        }
    }
    Ok((!message.is_empty()).then_some(message))
}

/// The most data that a line has room for beside the number of its band.
const MOST_BAND_DATA: usize = 65_515;

/// Writes into one of the bands that a connection is divided into.
pub(crate) struct BandWriter<Output> {
    pub output: Output,
    pub band: Channel,
}

impl<Output: Write> Write for BandWriter<Output> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let fits = bytes.len().min(MOST_BAND_DATA);
        let Some(chunk) = bytes.get(..fits).filter(|chunk| !chunk.is_empty()) else {
            return Ok(0);
        };
        band_to_write(self.band, chunk, &mut self.output)?;
        Ok(fits)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}

#[cfg(test)]
mod tests;
