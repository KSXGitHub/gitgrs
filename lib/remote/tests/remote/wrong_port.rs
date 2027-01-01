//! Servers that do not speak the protocol of the URL.

use crate::support::{follower, open, origin, session};
use gitgrs_remote::{FetchOptions, fetch};
use std::{
    io::{self, Write},
    net::{Shutdown, TcpListener},
    thread,
};

/// What a fetch fails with if the server says `greeting` to everybody and hangs up.
fn error_of(scheme: &str, greeting: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind to a free port");
    let address = listener.local_addr().expect("the address").to_string();
    // The thread waits for connections until the tests are over.
    thread::spawn(move || {
        for mut connection in listener.incoming().flatten() {
            // The client may hang up first.
            connection.write_all(greeting).ok();
            connection.shutdown(Shutdown::Write).ok();
            io::copy(&mut connection, &mut io::sink()).ok();
        }
    });
    let follower = follower(&format!("{scheme}://git@{address}/repository"));
    let options = FetchOptions::default();
    let outcome = fetch(&open(&follower), &origin(), options, &session());
    let error = outcome.expect_err("there is no repository");
    error.to_string().replace(&address, "SERVER")
}

#[test]
fn a_server_that_speaks_another_protocol_is_an_error() {
    let web = b"HTTP/1.1 400 Bad Request\r\n\r\n".as_slice();
    let secure_shell = b"SSH-2.0-OpenSSH_9.9\r\n".as_slice();
    for (scheme, greeting, expected) in [
        ("ssh", web, "SSH: SERVER closed the connection"),
        ("ssh", b"", "SSH: SERVER closed the connection"),
        ("http", secure_shell, "cannot connect to SERVER: protocol: "),
        ("http", b"", "cannot connect to SERVER: "),
        (
            "https",
            web,
            "cannot connect to SERVER: received corrupt message",
        ),
        ("https", b"", "cannot connect to SERVER: "),
        ("git", secure_shell, "Transport handshake failed: "),
        ("git", b"", "the server closed the connection unexpectedly"),
    ] {
        let error = error_of(scheme, greeting);
        assert!(error.starts_with(expected), "{scheme} {error}");
    }
}
