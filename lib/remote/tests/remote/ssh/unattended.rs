//! What a fetch does where nobody can help it.

use super::{PASSWORD, Scene, accepting, encrypted};
use crate::support::{Script, new_key};
use gitgrs_remote::{Credentials, NoPrompt, RemoteError};
use russh::keys::Algorithm;
use std::fs;

#[test]
fn a_key_with_a_passphrase_is_of_no_use_to_a_program_that_asks_nobody() {
    let key = new_key(Algorithm::Ed25519);
    let mut scene = Scene::new(accepting(&key), Script::default());
    scene.add_key("id_ed25519", &encrypted(&key));
    scene.session.credentials = Credentials::new(NoPrompt);
    let error = scene.fetch().expect_err("nobody knows the passphrase");
    assert!(
        matches!(error, RemoteError::AuthenticationCancelled { .. }),
        "{error:?}",
    );
}

/// To go on would be to trust a server that the file may speak against.
#[test]
fn known_hosts_that_cannot_be_read_end_the_connection() {
    let scene = Scene::with_unknown_host(PASSWORD, Script::default());
    let known_hosts = scene.home.join(".ssh/known_hosts");
    fs::create_dir_all(&known_hosts).expect("make a directory in the place of the file");
    let error = scene.fetch().expect_err("the file is a directory");
    assert!(
        matches!(&error, RemoteError::File { path, .. } if *path == known_hosts),
        "{error:?}",
    );
}
