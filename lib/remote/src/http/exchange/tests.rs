use super::answer;
use crate::{RemoteError, session::FailureSlot};
use std::io::{self, ErrorKind, Read};
use ureq::{Body, http::Response};

/// Fails as a socket does once the server was silent for too long.
struct Silence;

impl Read for Silence {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(ErrorKind::TimedOut.into())
    }
}

#[test]
fn a_server_that_stops_in_the_middle_of_an_answer_is_named() {
    let response = Response::new(Body::builder().reader(Silence));
    let failures = FailureSlot::default();
    let url = "https://host/repository/info/refs";
    let mut answer = answer(&failures, url, response).expect("the answer begins");
    answer.body.read(&mut [0]).expect_err("it does not go on");
    let reason = failures.take().expect("the reason is known");
    assert!(
        matches!(&reason, RemoteError::TimedOut { address } if address == "host:443"),
        "{reason:?}",
    );
}
