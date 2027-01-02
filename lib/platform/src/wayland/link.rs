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
    iter,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixStream,
    },
    path::Path,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, DispatchError, EventQueue, Proxy,
    backend::{WaylandError, protocol::ProtocolError},
    delegate_noop,
    globals::{GlobalError, GlobalList, registry_queue_init},
    protocol::wl_callback::WlCallback,
};

/// Takes the events for a window that there is not yet.
struct NoWindow;

pub(super) struct Link<Receiver: 'static = State> {
    connection: Connection,
    queue: EventQueue<Receiver>,
}

impl Link {
    /// Connect, and learn what the compositor can do.
    pub(super) fn connect(
        socket: &Path,
        patience: Duration,
    ) -> Result<(Self, GlobalList), PlatformError> {
        let unreachable = |source| PlatformError::ConnectWayland {
            socket: socket.to_owned(),
            source,
        };
        let stream = UnixStream::connect(socket).map_err(unreachable)?;
        let connection = Connection::from_socket(stream)
            .map_err(|_| unreachable(ErrorKind::Unsupported.into()))?;
        // What comes after this waits for the compositor without an end.
        let mut link = Link {
            queue: connection.new_event_queue(),
            connection: connection.clone(),
        };
        link.round_trip(&mut NoWindow, patience)?;
        let (globals, queue) = registry_queue_init(&connection).map_err(|error| match error {
            GlobalError::Backend(error) => lost(error),
            GlobalError::InvalidId(_) => unreachable(ErrorKind::InvalidData.into()),
        })?;
        Ok((Self { connection, queue }, globals))
    }

    pub(super) fn queue(&self) -> &EventQueue<State> {
        &self.queue
    }
}

impl<Receiver: Dispatch<WlCallback, ()>> Link<Receiver> {
    /// Wait until the compositor has seen everything so far, and take its answers.
    pub(super) fn round_trip(
        &mut self,
        receiver: &mut Receiver,
        patience: Duration,
    ) -> Result<(), PlatformError> {
        let question = self.ask();
        let deadline = Instant::now().checked_add(patience);
        while question.is_alive() {
            let left = deadline.map(time_until);
            if left == Some(Duration::ZERO) {
                return Err(PlatformError::WaylandSilent);
            }
            self.wait(None, iter::empty(), left)?;
            self.receive(receiver)?;
        }
        Ok(())
    }

    /// Take the events that are there.
    pub(super) fn receive(&mut self, receiver: &mut Receiver) -> Result<(), PlatformError> {
        self.queue.dispatch_pending(receiver).map_err(failed)?;
        if let Some(guard) = self.queue.prepare_read() {
            match guard.read() {
                Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
                outcome => {
                    outcome.map_err(lost)?;
                }
            }
            self.queue.dispatch_pending(receiver).map_err(failed)?;
        }
        Ok(())
    }

    /// Ask the compositor to answer once it has seen everything so far. The question is alive
    /// until then.
    pub(super) fn ask(&self) -> WlCallback {
        let display = self.connection.display();
        display.sync(&self.queue.handle(), ())
    }

    /// Send the requests. Returns whether some are left, because the compositor is slow.
    fn flush(&self) -> Result<bool, PlatformError> {
        match self.connection.flush() {
            Ok(()) => Ok(false),
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => Ok(true),
            Err(error) => Err(lost(error)),
        }
    }

    /// Send the requests, and sleep until there are events or news, until one of the others
    /// has something, or until the time is up.
    pub(super) fn wait<'source>(
        &'source self,
        news: Option<&'source WindowHandle>,
        others: impl Iterator<Item = (BorrowedFd<'source>, PollFlags)>,
        timeout: Option<Duration>,
    ) -> Result<(), PlatformError> {
        let wanted = match self.flush()? {
            true => PollFlags::IN | PollFlags::OUT,
            false => PollFlags::IN,
        };
        let descriptor = self.connection.as_fd();
        let own = [(descriptor, wanted)].into_iter();
        let news = news.map(|news| (news.as_fd(), PollFlags::IN));
        let mut sources: Vec<_> = own
            .chain(news)
            .chain(others)
            .map(|(descriptor, wanted)| PollFd::from_borrowed_fd(descriptor, wanted))
            .collect();
        sleep(&mut sources, timeout).map_err(PlatformError::Wait)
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

delegate_noop!(State: ignore WlCallback);
delegate_noop!(NoWindow: ignore WlCallback);
