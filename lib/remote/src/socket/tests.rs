use super::{Address, Attributed, Socket, resolve};
use crate::{RemoteError, session::FailureSlot};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

/// A socket, and the other end of its connection.
fn connected(cancel: &Cancel) -> (Socket, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind to a free port");
    let address = Address {
        host: "127.0.0.1".to_owned(),
        port: listener.local_addr().expect("the port").port(),
    };
    let socket = Socket::connect(&address, cancel).expect("connect");
    let (peer, _) = listener.accept().expect("accept");
    (socket, peer)
}

#[test]
fn a_read_waits_for_a_slow_server() {
    let (mut socket, mut peer) = connected(&Cancel::default());
    let mut buffer = [0; 10];
    thread::scope(|scope| {
        scope.spawn(move || {
            // Longer than the time after which the cancellation is looked at.
            thread::sleep(Duration::from_millis(150));
            peer.write_all(b"late").expect("write");
        });
        assert_eq!(socket.read(&mut buffer).expect("read"), 4);
    });
    assert_eq!(socket.read(&mut buffer).expect("the end"), 0);
}

#[test]
fn a_read_gives_up_when_it_is_cancelled_or_takes_too_long() {
    let cancel = Cancel::default();
    let (mut socket, _peer) = connected(&cancel);
    let limit = Duration::from_millis(60);
    let error = socket.read_within(limit, &mut [0]).expect_err("silence");
    assert_eq!(error.kind(), ErrorKind::TimedOut);
    cancel.cancel();
    let start = Instant::now();
    let error = socket.read(&mut [0]).expect_err("cancelled");
    assert_eq!(error.kind(), ErrorKind::ConnectionAborted);
    assert!(start.elapsed() < Duration::from_secs(1));
}

/// A peer that closes a socket before it has read everything resets the
/// connection.
#[test]
fn a_broken_connection_is_an_error_at_once() {
    let (mut socket, peer) = connected(&Cancel::default());
    socket.write_all(b"unread").expect("write");
    let mut received = [0; 6];
    while peer.peek(&mut received).expect("look") < received.len() {
        thread::yield_now();
    }
    drop(peer);
    let limit = Duration::from_secs(5);
    let error = socket.read_within(limit, &mut [0]).expect_err("a reset");
    assert_eq!(error.kind(), ErrorKind::ConnectionReset);
}

/// Fails with an error of this kind.
struct Failing(ErrorKind);

impl Read for Failing {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(self.0.into())
    }
}

#[test]
fn a_server_is_named_if_it_stopped_answering_and_for_nothing_else() {
    for (kind, is_named) in [
        (ErrorKind::TimedOut, true),
        (ErrorKind::ConnectionReset, false),
    ] {
        let failures = FailureSlot::default();
        let mut stream = Attributed {
            stream: Failing(kind),
            address: Address {
                host: "host".to_owned(),
                port: 1,
            },
            failures: failures.clone(),
        };
        let error = stream.read(&mut [0]).expect_err("it fails");
        assert_eq!(error.kind() != kind, is_named);
        let reason = failures.take().map(|reason| reason.to_string());
        assert_eq!(
            reason,
            is_named.then(|| "host:1 stopped answering".to_owned()),
        );
    }
}

#[test]
fn a_connection_is_idle_while_it_is_open_and_nothing_has_arrived() {
    let (socket, mut peer) = connected(&Cancel::default());
    assert!(socket.is_idle());
    peer.write_all(b"unexpected").expect("write");
    assert!(arrives(&socket));
    let (socket, peer) = connected(&Cancel::default());
    drop(peer);
    assert!(arrives(&socket));
}

/// Whether the socket notices within a second that it is not idle any more.
fn arrives(socket: &Socket) -> bool {
    let start = Instant::now();
    while socket.is_idle() {
        if start.elapsed() > Duration::from_secs(1) {
            return false;
        }
        thread::yield_now();
    }
    true
}

#[test]
fn a_host_without_an_address_is_not_found() {
    let address = Address {
        host: "no such host".to_owned(),
        port: 1,
    };
    let error = resolve(&address).expect_err("not a host name");
    assert!(
        matches!(&error, RemoteError::HostNotFound { host } if *host == address.host),
        "{error:?}",
    );
}
