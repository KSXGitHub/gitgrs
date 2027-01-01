use crate::{
    RemoteError,
    interruptible::interruptible,
    session::FailureSlot,
    socket::{Address, Socket, connect_to_any, connection_error, resolve},
};
use gitgrs_worker::Cancel;
use std::io::{self, Write};
use ureq::{
    Error,
    config::Config,
    http::Uri,
    unversioned::{
        resolver::{ResolvedSocketAddrs, Resolver},
        transport::{
            Buffers, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout, Transport,
        },
    },
};

/// Looks up hosts and opens sockets in a way that the cancellation can end.
#[derive(Clone, Debug)]
pub(super) struct Network {
    pub cancel: Cancel,
    pub failures: FailureSlot,
}

impl Network {
    fn failed(&self, error: RemoteError) -> Error {
        Error::Io(self.failures.record(error))
    }
}

impl Resolver for Network {
    fn resolve(&self, uri: &Uri, _: &Config, _: NextTimeout) -> Result<ResolvedSocketAddrs, Error> {
        let address = address_of(uri);
        let found = interruptible(&self.cancel, move || resolve(&address))
            .flatten()
            .map_err(|error| self.failed(error))?;
        let mut kept = self.empty();
        for address in found.into_iter().take(MOST_ADDRESSES) {
            kept.push(address);
        }
        Ok(kept)
    }
}

/// How many addresses of one host `ResolvedSocketAddrs` has room for.
const MOST_ADDRESSES: usize = 16;

impl<Previous: Transport> Connector<Previous> for Network {
    type Out = Either<Previous, Wire>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        previous: Option<Previous>,
    ) -> Result<Option<Self::Out>, Error> {
        if let Some(previous) = previous {
            return Ok(Some(Either::A(previous)));
        }
        let address = address_of(details.uri);
        let candidates = details.addrs.iter().copied().collect::<Vec<_>>();
        let socket = interruptible(&self.cancel, move || connect_to_any(&candidates))
            .and_then(|outcome| {
                outcome
                    .and_then(|stream| Socket::new(stream, &self.cancel))
                    .map_err(|source| connection_error(&address, source))
            })
            .map_err(|error| self.failed(error))?;
        let config = details.config;
        Ok(Some(Either::B(Wire {
            socket,
            buffers: LazyBuffers::new(
                config.input_buffer_size().max(1),
                config.output_buffer_size().max(1),
            ),
        })))
    }
}

fn address_of(uri: &Uri) -> Address {
    let default_port = match uri.scheme_str() {
        Some("http") => 80,
        Some("https") => 443,
        _ => 1080,
    };
    Address {
        host: uri
            .host()
            .unwrap_or_default()
            .trim_matches(['[', ']'])
            .to_owned(),
        port: uri.port_u16().unwrap_or(default_port),
    }
}

/// An open connection to a server or to a proxy.
#[derive(Debug)]
pub(super) struct Wire {
    socket: Socket,
    buffers: LazyBuffers,
}

impl Transport for Wire {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, _: NextTimeout) -> Result<(), Error> {
        let output = self.buffers.output().get(..amount);
        let output = output.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.socket.write_all(output)?)
    }

    fn await_input(&mut self, _: NextTimeout) -> Result<bool, Error> {
        let amount = io::Read::read(&mut self.socket, self.buffers.input_append_buf())?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.socket.is_idle()
    }
}
