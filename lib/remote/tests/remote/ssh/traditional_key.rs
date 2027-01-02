use super::Scene;
use crate::support::{Script, SshOptions};
use pretty_assertions::assert_eq;
use russh::keys::PublicKey;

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

#[test]
fn a_key_in_the_traditional_form_is_opened_by_its_passphrase() {
    let options = SshOptions {
        keys: vec![PublicKey::from_openssh(PUBLIC_KEY).expect("a public key")],
        ..SshOptions::default()
    };
    let scene = Scene::new(options, Script::default().with_passphrases(["secret"]));
    scene.home.write(".ssh/id_ecdsa", KEY);
    scene.fetch().expect("fetch");
    scene.assert_fetched();
    assert_eq!(scene.script.questions(), ["passphrase of id_ecdsa"]);
}
