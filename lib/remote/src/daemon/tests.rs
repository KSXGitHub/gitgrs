use super::{connection, daemon_path};
use crate::{RemoteError, RemoteUrl, session::FailureSlot};
use gix_transport::{Protocol, Service, client::blocking_io::Transport};
use pretty_assertions::assert_eq;
use std::io::{self, ErrorKind, Read, Write};

#[test]
fn every_path_starts_with_a_slash() {
    for path in ["/repository", "/~user/repository"] {
        let url = RemoteUrl::parse(format!("git://host{path}")).expect("a URL");
        assert_eq!(daemon_path(&url), path);
    }
}

/// Fails as a socket does once the server was silent for too long.
struct Silence;

impl Read for Silence {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(ErrorKind::TimedOut.into())
    }
}

impl Write for Silence {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::TimedOut.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_server_that_stops_answering_is_named() {
    let url = RemoteUrl::parse("git://host/repository").expect("a URL");
    let assert_named = |reader: &mut dyn Read, writer: &mut dyn Write| {
        let failures = FailureSlot::default();
        connection(&url, Protocol::V2, &failures, reader, writer)
            .handshake(Service::UploadPack, &[])
            .err()
            .expect("there is no answer");
        let reason = failures.take().expect("the reason is known");
        assert!(
            matches!(&reason, RemoteError::TimedOut { address } if address == "host:9418"),
            "{reason:?}",
        );
    };
    assert_named(&mut Silence, &mut io::sink());
    assert_named(&mut io::empty(), &mut Silence);
}
