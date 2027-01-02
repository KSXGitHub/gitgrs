//! The connection to the compositor.

use super::State;
use crate::{
    error::PlatformError,
    handle::WindowHandle,
    window_system::{sleep, time_until},
};
use rustix::event::{PollFd, PollFlags};
use std::{
    io::ErrorKind,
    os::{fd::AsFd, unix::net::UnixStream},
    path::Path,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, DispatchError, EventQueue,
    backend::{WaylandError, protocol::ProtocolError},
    globals::{GlobalError, GlobalList, registry_queue_init},
};

/// How long a window that closes waits for the compositor to take its last requests.
const PATIENCE: Duration = Duration::from_secs(1);

pub(super) struct Link {
    connection: Connection,
    queue: EventQueue<State>,
}

impl Link {
    /// Connect, and learn what the compositor can do.
    pub(super) fn connect(socket: &Path) -> Result<(Self, GlobalList), PlatformError> {
        let unreachable = |source| PlatformError::ConnectWayland {
            socket: socket.to_owned(),
            source,
        };
        let stream = UnixStream::connect(socket).map_err(unreachable)?;
        let connection = Connection::from_socket(stream)
            .map_err(|_| unreachable(ErrorKind::Unsupported.into()))?;
        let (globals, queue) = registry_queue_init(&connection).map_err(|error| match error {
            GlobalError::Backend(error) => lost(error),
            GlobalError::InvalidId(_) => unreachable(ErrorKind::InvalidData.into()),
        })?;
        Ok((Self { connection, queue }, globals))
    }

    pub(super) fn queue(&self) -> &EventQueue<State> {
        &self.queue
    }

    /// Wait until the compositor has seen everything so far, and take its answers.
    pub(super) fn round_trip(&mut self, state: &mut State) -> Result<(), PlatformError> {
        self.queue.roundtrip(state).map_err(failed)?;
        Ok(())
    }

    /// Take the events that are there.
    pub(super) fn receive(&mut self, state: &mut State) -> Result<(), PlatformError> {
        self.queue.dispatch_pending(state).map_err(failed)?;
        if let Some(guard) = self.queue.prepare_read() {
            match guard.read() {
                Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
                outcome => {
                    outcome.map_err(lost)?;
                }
            }
            self.queue.dispatch_pending(state).map_err(failed)?;
        }
        Ok(())
    }

    /// Send the requests. Returns whether some are left, because the compositor is slow.
    fn flush(&self) -> Result<bool, PlatformError> {
        match self.connection.flush() {
            Ok(()) => Ok(false),
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => Ok(true),
            Err(error) => Err(lost(error)),
        }
    }

    /// Send the requests, and sleep until there are events or news, or until the time is up.
    pub(super) fn wait(
        &self,
        news: &WindowHandle,
        timeout: Option<Duration>,
    ) -> Result<(), PlatformError> {
        let wanted = match self.flush()? {
            true => PollFlags::IN | PollFlags::OUT,
            false => PollFlags::IN,
        };
        let descriptor = self.connection.as_fd();
        let mut sources = [
            PollFd::new(&descriptor, wanted),
            PollFd::new(news, PollFlags::IN),
        ];
        sleep(&mut sources, timeout).map_err(PlatformError::Wait)
    }

    /// Send the last requests.
    pub(super) fn finish(&self) -> Result<(), PlatformError> {
        let deadline = Instant::now().checked_add(PATIENCE);
        while self.flush()? {
            let Some(patience) = deadline.map(time_until).filter(|left| !left.is_zero()) else {
                break;
            };
            let descriptor = self.connection.as_fd();
            let mut source = [PollFd::new(&descriptor, PollFlags::OUT)];
            sleep(&mut source, Some(patience)).map_err(PlatformError::Wait)?;
        }
        Ok(())
    }
}

fn failed(error: DispatchError) -> PlatformError {
    match error {
        DispatchError::Backend(error) => lost(error),
        DispatchError::BadMessage { interface, .. } => PlatformError::WaylandRefused {
            interface: interface.to_owned(),
            reason: "it sent a message that makes no sense".to_owned(),
        },
    }
}

fn lost(error: WaylandError) -> PlatformError {
    match error {
        WaylandError::Io(error) => PlatformError::WaylandLost(error),
        WaylandError::Protocol(ProtocolError {
            object_interface,
            message,
            ..
        }) => PlatformError::WaylandRefused {
            interface: object_interface,
            reason: message,
        },
    }
}
