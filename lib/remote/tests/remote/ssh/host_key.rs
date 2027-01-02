use super::{PASSWORD, Scene};
use crate::support::{Script, SshOptions, new_key};
use gitgrs_remote::{Credentials, HostDecision, NoPrompt, RemoteError};
use pretty_assertions::assert_eq;
use russh::keys::{Algorithm, EcdsaCurve};
use std::{fs, path::Path};

#[test]
fn an_unknown_server_is_trusted_for_as_long_as_the_user_says() {
    let logins = [("git", "right"); 3];
    let script = Script::default()
        .with_logins(logins)
        .with_host_decision(HostDecision::TrustOnce)
        .with_host_decision(HostDecision::TrustAlways);
    let scene = Scene::with_unknown_host(PASSWORD, script);
    // The configuration of the system may say otherwise.
    scene.home.write(".ssh/config", "HashKnownHosts no\n");
    let known_hosts = scene.home.path().join(".ssh/known_hosts");
    scene.fetch().expect("trusted once");
    assert!(!known_hosts.exists());
    scene.fetch().expect("trusted from now on");
    assert_eq!(
        fs::read_to_string(known_hosts).expect("the file was created"),
        scene.server.known_hosts_line(scene.server.host_key()),
    );
    scene.fetch().expect("known");
    let questions = scene.script.questions();
    let about_trust = questions.iter().filter(|text| text.starts_with("trust"));
    assert_eq!(
        about_trust.collect::<Vec<_>>(),
        ["trust 127.0.0.1 ssh-ed25519"; 2],
    );
}

#[test]
fn a_server_that_is_not_trusted_learns_nothing_about_the_user() {
    let script = Script::default().with_logins([("git", "right")]);
    let scene = Scene::with_unknown_host(PASSWORD, script);
    let error = scene.fetch().expect_err("the prompt refuses");
    assert!(
        matches!(error, RemoteError::HostKeyRefused { .. }),
        "{error:?}",
    );
    assert_eq!(scene.server.events(), [""; 0]);
}

#[test]
fn a_changed_key_of_a_server_is_an_error_whatever_the_configuration_says() {
    let scene = Scene::with_unknown_host(PASSWORD, Script::default());
    let old = scene.server.known_hosts_line(&new_key(Algorithm::Ed25519));
    scene
        .home
        .write(".ssh/known_hosts", format!("# a comment\n{old}"));
    scene
        .home
        .write(".ssh/config", "StrictHostKeyChecking no\n");
    let error = scene.fetch().expect_err("the key has changed");
    let expected = scene.home.path().join(".ssh/known_hosts");
    assert!(
        matches!(&error, RemoteError::HostKeyChanged { file, line: 2, .. } if *file == expected),
        "{error:?}",
    );
    assert_eq!(scene.server.events(), [""; 0]);
    assert_eq!(scene.script.questions(), [""; 0]);
}

#[test]
fn a_revoked_key_is_an_error_even_if_the_server_is_known() {
    let scene = Scene::with_unknown_host(PASSWORD, Script::default());
    let known = scene.server.known_hosts_line(scene.server.host_key());
    let lines = format!("{known}@revoked {known}");
    scene.home.write(".ssh/known_hosts", lines);
    let error = scene.fetch().expect_err("the key is revoked");
    let expected = scene.home.path().join(".ssh/known_hosts");
    assert!(
        matches!(&error, RemoteError::HostKeyRevoked { file, line: 2, .. } if *file == expected),
        "{error:?}",
    );
    assert_eq!(scene.server.events(), [""; 0]);
    assert_eq!(scene.script.questions(), [""; 0]);
}

#[test]
fn the_configuration_can_decide_about_an_unknown_server() {
    let logins = Script::default().with_logins([("git", "right")]);
    let scene = Scene::with_unknown_host(PASSWORD, logins);
    let known_hosts = scene.home.path().join(".ssh/known_hosts");
    scene.home.write(
        ".ssh/config",
        "HashKnownHosts no\nStrictHostKeyChecking yes\n",
    );
    let error = scene.fetch().expect_err("an unknown server");
    assert!(
        matches!(error, RemoteError::HostKeyRefused { .. }),
        "{error:?}",
    );
    assert!(!known_hosts.exists());
    assert_eq!(scene.script.questions(), [""; 0]);
    scene.home.write(
        ".ssh/config",
        "HashKnownHosts no\nStrictHostKeyChecking accept-new\n",
    );
    scene.fetch().expect("accepted");
    assert_eq!(
        fs::read_to_string(known_hosts).expect("the file was created"),
        scene.server.known_hosts_line(scene.server.host_key()),
    );
    assert_eq!(scene.script.questions(), ["password of git"]);
}

/// Whoever is asked can choose to trust the server without storing its key.
#[test]
fn a_key_that_cannot_be_stored_matters_only_to_a_user_who_asked_for_it() {
    let script = Script::default()
        .with_logins([("git", "right")])
        .with_host_decision(HostDecision::TrustAlways);
    let scene = Scene::with_unknown_host(PASSWORD, script);
    // Nobody can create a directory there.
    let file = "/proc/nowhere/known_hosts";
    let config = format!("UserKnownHostsFile {file}\n");
    scene.home.write(".ssh/config", &config);
    let error = scene.fetch().expect_err("the key is not stored");
    assert!(
        matches!(&error, RemoteError::File { path, .. } if path == Path::new(file)),
        "{error:?}",
    );
    let config = format!("{config}StrictHostKeyChecking accept-new\n");
    scene.home.write(".ssh/config", config);
    scene.fetch().expect("accepted");
}

#[test]
fn a_program_that_asks_nobody_trusts_no_unknown_server() {
    let mut scene = Scene::with_unknown_host(PASSWORD, Script::default());
    scene.session.credentials = Credentials::new(NoPrompt);
    let error = scene.fetch().expect_err("nobody trusts the server");
    assert!(
        matches!(error, RemoteError::HostKeyRefused { .. }),
        "{error:?}",
    );
}

/// Without the preference, the server would show the kind that comes first, and
/// that one is not known.
#[test]
fn a_server_is_asked_for_the_kind_of_key_that_is_known() {
    let keys = [
        new_key(Algorithm::Ed25519),
        new_key(Algorithm::Ecdsa {
            curve: EcdsaCurve::NistP384,
        }),
    ];
    let options = SshOptions {
        host_keys: keys.to_vec(),
        ..PASSWORD
    };
    let script = Script::default().with_logins([("git", "right")]);
    let scene = Scene::with_unknown_host(options, script);
    let line = scene.server.known_hosts_line(&keys[1]);
    scene.home.write(".ssh/known_hosts", &line);
    scene.fetch().expect("fetch");
    assert_eq!(scene.script.questions(), ["password of git"]);
}

/// As `ssh` does. The server proves that it has the private half.
#[test]
fn a_key_that_is_known_without_a_port_is_known_at_every_port() {
    let script = Script::default().with_logins([("git", "right")]);
    let scene = Scene::with_unknown_host(PASSWORD, script);
    let key = scene.server.host_key();
    let text = key.public_key().to_openssh().expect("the text of a key");
    let other = new_key(Algorithm::Ed25519);
    let other = other.public_key().to_openssh().expect("the text of a key");
    let write = |lines: &str| scene.home.write(".ssh/known_hosts", lines);
    write(&format!("127.0.0.1 {text}\n"));
    scene.fetch().expect("known");
    scene.assert_fetched();
    write(&format!("127.0.0.1 {other}\n"));
    let error = scene.fetch().expect_err("the prompt refuses");
    assert!(
        matches!(error, RemoteError::HostKeyRefused { .. }),
        "{error:?}",
    );
    write(&format!("127.0.0.1 {text}\n@revoked 127.0.0.1 {text}\n"));
    let error = scene.fetch().expect_err("the key is revoked");
    assert!(
        matches!(error, RemoteError::HostKeyRevoked { line: 2, .. }),
        "{error:?}",
    );
    let questions = scene.script.questions();
    let about_trust = questions.iter().filter(|text| text.starts_with("trust"));
    assert_eq!(about_trust.count(), 1, "{questions:?}");
}
