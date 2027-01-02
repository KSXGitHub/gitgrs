use super::{PASSWORD, Scene, accepting};
use crate::support::{Script, SshOptions, new_key};
use gitgrs_remote::RemoteError;
use pretty_assertions::assert_eq;
use russh::keys::{Algorithm, PublicKey};

/// Written by `ssh-keygen -t ecdsa -m PEM`.
const KEY: &str = "\
-----BEGIN EC PRIVATE KEY-----
Proc-Type: 4,ENCRYPTED
DEK-Info: AES-128-CBC,FD53B87F0CB47E52A62B12FDF3C70C8E

G8wvWS9MRxV6tfaOGhfUERJHYc9TJMJYR68Zwzk9X6+x0ZsyxyNzSPAISCPAe61O
QSoQvg40qmbcKVw15yvmNK9X05fM0cumoq5MVHZgYncVgz5vHSMIBPleNm43C007
DjQqRYln8l9ME5OzCy27ujtmLV+3ExqKKQfatnjs+28=
-----END EC PRIVATE KEY-----
";

const PUBLIC_KEY: &str = "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBB1I5DZXDSokUzNwRa7mtxM46P/7+4wrevayRcFgi/t1/gTW38+pY64vxiCWE3d0sHzJohFiDWw6hngwhvs1uxE=";

fn public_key() -> PublicKey {
    PublicKey::from_openssh(PUBLIC_KEY).expect("a public key")
}

/// The right passphrase would be called wrong as often as the user enters it.
#[test]
fn a_key_that_gitgrs_cannot_open_is_named_instead_of_asking_for_its_passphrase() {
    let options = SshOptions {
        keys: vec![public_key()],
        ..SshOptions::default()
    };
    let scene = Scene::new(options, Script::default().with_passphrases(["secret"]));
    scene.home.write(".ssh/id_ecdsa", KEY);
    let error = scene.fetch().expect_err("the key cannot be opened");
    let file = scene.home.path().join(".ssh/id_ecdsa");
    assert!(
        matches!(&error, RemoteError::UnsupportedKey { file: named } if *named == file),
        "{error:?}",
    );
    assert!(error.to_string().contains("ssh-keygen -p -f"), "{error}");
    assert_eq!(scene.script.questions(), [""; 0]);
}

#[test]
fn another_key_is_used_where_one_cannot_be_opened() {
    let key = new_key(Algorithm::Rsa { hash: None });
    let scene = Scene::new(accepting(&key), Script::default());
    scene.home.write(".ssh/id_ecdsa", KEY);
    scene.add_key("id_rsa", &key);
    scene.fetch().expect("fetch");
    scene.assert_fetched();
}

#[test]
fn a_key_that_the_server_does_not_want_is_not_to_blame() {
    let scene = Scene::new(accepting(&new_key(Algorithm::Ed25519)), Script::default());
    scene.home.write(".ssh/id_ecdsa", KEY);
    let public = public_key().to_openssh().expect("the text of a key");
    scene.home.write(".ssh/id_ecdsa.pub", &public);
    let error = scene.fetch().expect_err("no key is known");
    assert!(
        matches!(error, RemoteError::NoAcceptedKey { .. }),
        "{error:?}",
    );
}

#[test]
fn a_user_without_the_password_hears_of_the_key() {
    let options = SshOptions {
        keys: vec![public_key()],
        ..PASSWORD
    };
    let scene = Scene::new(options, Script::default());
    scene.home.write(".ssh/id_ecdsa", KEY);
    let error = scene.fetch().expect_err("nobody knows the password");
    assert!(
        matches!(error, RemoteError::UnsupportedKey { .. }),
        "{error:?}",
    );
}
