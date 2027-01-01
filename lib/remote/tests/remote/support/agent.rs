//! An SSH agent that holds one key.

use russh::keys::{PrivateKey, signature::Signer, ssh_encoding::Encode, ssh_key::Signature};
use std::{
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    thread,
};

const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;

struct Agent {
    key: PrivateKey,
}

/// Answer at `socket` until the test ends.
pub fn start_agent(socket: &Path, key: PrivateKey) {
    let listener = UnixListener::bind(socket).expect("bind to a new socket");
    let agent = Agent { key };
    thread::spawn(move || {
        for client in listener.incoming().flatten() {
            agent.serve(client);
        }
    });
}

impl Agent {
    fn serve(&self, mut client: UnixStream) {
        let mut length = [0; 4];
        while client.read_exact(&mut length).is_ok() {
            let mut request = vec![0; u32::from_be_bytes(length) as usize];
            client.read_exact(&mut request).expect("read a request");
            let answer = encoded(&self.answer(&request)[..]);
            client.write_all(&answer).expect("write an answer");
        }
    }

    fn answer(&self, request: &[u8]) -> Vec<u8> {
        let public = self.key.public_key().to_bytes().expect("a public key");
        match request {
            [REQUEST_IDENTITIES] => {
                let head = [IDENTITIES_ANSWER, 0, 0, 0, 1];
                [&head[..], &encoded(&public[..]), &encoded("a comment")].concat()
            }
            [SIGN_REQUEST, fields @ ..] => {
                let rest = &fields[4 + public.len()..];
                let length = u32::from_be_bytes(rest[..4].try_into().expect("a length"));
                let data = &rest[4..][..length as usize];
                let signature: Signature = self.key.try_sign(data).expect("a signature");
                let signature = Vec::try_from(signature).expect("write to memory");
                [&[SIGN_RESPONSE], &encoded(&signature[..])[..]].concat()
            }
            request => panic!("unexpected request {request:?}"),
        }
    }
}

/// A value after its length.
fn encoded(value: &(impl Encode + ?Sized)) -> Vec<u8> {
    let mut bytes = Vec::new();
    value.encode(&mut bytes).expect("write to memory");
    bytes
}
