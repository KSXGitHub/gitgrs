use super::{BusAddress, connect, parse};
use pretty_assertions::assert_eq;
use std::{io::ErrorKind, os::unix::net::UnixListener};
use tempfile::tempdir;

#[test]
fn local_sockets_are_understood() {
    assert_eq!(
        parse("unix:path=/run/user/1000/bus,guid=0123"),
        Some(BusAddress::Path(b"/run/user/1000/bus".to_vec())),
    );
    assert_eq!(
        parse("unix:guid=0123,abstract=/tmp/dbus-X%2c%20y"),
        Some(BusAddress::Abstract(b"/tmp/dbus-X, y".to_vec())),
    );
}

#[test]
fn other_transports_and_malformed_addresses_are_skipped() {
    for address in [
        "tcp:host=localhost,port=1",
        "unix:guid=0123",
        "unix:path=%2",
        "unix:path=%zz",
        "",
    ] {
        assert_eq!(parse(address), None, "{address:?}");
    }
}

#[test]
fn the_first_address_that_answers_is_used() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("bus");
    let _listener = UnixListener::bind(&path).unwrap();
    let addresses = format!(
        "tcp:port=1;unix:path={0}/none;unix:path={0}/bus",
        directory.path().display(),
    );
    connect(&addresses).unwrap();
}

#[test]
fn a_list_without_a_reachable_address_fails() {
    assert_eq!(
        connect("unix:path=/nowhere/bus").unwrap_err().kind(),
        ErrorKind::NotFound,
    );
    assert_eq!(
        connect("tcp:port=1").unwrap_err().kind(),
        ErrorKind::Unsupported,
    );
}
