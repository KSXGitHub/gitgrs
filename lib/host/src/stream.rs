use crate::Host;
use std::io::{self, Read, Write};

pub trait IoCopy {
    fn copy(from: &mut dyn Read, to: &mut dyn Write) -> io::Result<u64>;
}

impl IoCopy for Host {
    fn copy(from: &mut dyn Read, to: &mut dyn Write) -> io::Result<u64> {
        io::copy(from, to)
    }
}
