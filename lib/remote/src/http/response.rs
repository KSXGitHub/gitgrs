use std::{
    io::{self, BufRead, Read},
    mem,
};

type Opened = Box<dyn BufRead + Send>;
type Open = Box<dyn FnOnce() -> io::Result<Opened> + Send>;

/// A part of a response, which a request that is still being written has only
/// once somebody asks for it.
pub(super) enum Part {
    Ready(Opened),
    Pending(Open),
    Failed,
}

impl Part {
    pub(super) fn ready(reader: impl BufRead + Send + 'static) -> Self {
        Self::Ready(Box::new(reader))
    }

    pub(super) fn pending(open: impl FnOnce() -> io::Result<Opened> + Send + 'static) -> Self {
        Self::Pending(Box::new(open))
    }

    fn open(&mut self) -> io::Result<&mut Opened> {
        *self = match mem::replace(self, Self::Failed) {
            Self::Pending(open) => Self::Ready(open()?),
            opened => opened,
        };
        match self {
            Self::Ready(reader) => Ok(reader),
            Self::Pending(_) | Self::Failed => Err(io::Error::other("the request has failed")),
        }
    }
}

impl Read for Part {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.open()?.read(buffer)
    }
}

impl BufRead for Part {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.open()?.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        if let Self::Ready(reader) = self {
            reader.consume(amount);
        }
    }
}
