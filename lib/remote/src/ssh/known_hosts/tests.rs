use super::{KnownKeys, Position, Verdict, append};
use pretty_assertions::assert_eq;
use russh::keys::{Algorithm, EcdsaCurve, PrivateKey, PublicKey, key::safe_rng};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

fn new_key(algorithm: Algorithm) -> PublicKey {
    let key = PrivateKey::random(&mut safe_rng(), algorithm).expect("create a key");
    key.public_key().clone()
}

fn ed25519() -> PublicKey {
    new_key(Algorithm::Ed25519)
}

fn text(key: &PublicKey) -> String {
    key.to_openssh().expect("the text of a key")
}

fn judge(content: &str, name: &str, key: &PublicKey) -> Verdict {
    let directory = TempDir::new().expect("a temporary directory");
    let file = directory.path().join("known_hosts");
    fs::write(&file, content).expect("write a file");
    let missing = directory.path().join("missing");
    let verdict = KnownKeys::read(&[missing, file], name)
        .expect("read the files")
        .judge(key);
    match verdict {
        Verdict::Changed(position) => Verdict::Changed(without_directory(&position)),
        Verdict::Revoked(position) => Verdict::Revoked(without_directory(&position)),
        other => other,
    }
}

fn without_directory(position: &Position) -> Position {
    Position {
        file: PathBuf::from(position.file.file_name().expect("a name")),
        line: position.line,
    }
}

fn at_line(line: usize) -> Position {
    Position {
        file: PathBuf::from("known_hosts"),
        line,
    }
}

const NEW: Verdict = Verdict::Unknown {
    has_other_key: false,
};

#[test]
fn an_entry_names_its_hosts_by_patterns() {
    let key = ed25519();
    let content = format!(
        "a.com,*.b.com,!x.b.com,[c.com]:22022 {} someone\n",
        text(&key),
    );
    for (name, expected) in [
        ("a.com", Verdict::Known),
        ("A.com", Verdict::Known),
        ("y.b.com", Verdict::Known),
        ("x.b.com", NEW),
        ("[c.com]:22022", Verdict::Known),
        ("c.com", NEW),
        ("[a.com]:22022", NEW),
    ] {
        assert_eq!(judge(&content, name, &key), expected, "{name}");
    }
}

/// The hash is the HMAC-SHA1 of `[git.example.com]:2222` as the `hmac` module of
/// Python computes it, with the bytes from 0 to 19 as the key.
#[test]
fn an_entry_can_hide_the_name_of_its_host() {
    let key = ed25519();
    let hashed = "|1|AAECAwQFBgcICQoLDA0ODxAREhM=|iB8ji+G7JiWchxZqOjryGAnIiTo=";
    let content = format!("{hashed} {}\n", text(&key));
    assert_eq!(
        judge(&content, "[git.example.com]:2222", &key),
        Verdict::Known,
    );
    assert_eq!(judge(&content, "[git.example.com]:2223", &key), NEW);
}

#[test]
fn another_key_of_the_same_kind_is_a_change_and_one_of_another_kind_is_not() {
    let (old, new) = (ed25519(), ed25519());
    let other_kind = new_key(Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP256,
    });
    let content = format!(
        "# a comment\n\nhost {}\nelsewhere {}\n",
        text(&old),
        text(&new),
    );
    assert_eq!(judge(&content, "host", &old), Verdict::Known);
    assert_eq!(judge(&content, "host", &new), Verdict::Changed(at_line(3)));
    assert_eq!(
        judge(&content, "host", &other_kind),
        Verdict::Unknown {
            has_other_key: true,
        },
    );
    let both = format!("{content}host {}\n", text(&new));
    assert_eq!(judge(&both, "host", &new), Verdict::Known);
}

#[test]
fn a_revoked_key_is_refused_even_if_another_entry_trusts_it() {
    let key = ed25519();
    let content = format!("host {0}\n@revoked * {0}\n", text(&key));
    assert_eq!(judge(&content, "host", &key), Verdict::Revoked(at_line(2)));
    let other = ed25519();
    assert_eq!(
        judge(&content, "host", &other),
        Verdict::Changed(at_line(1)),
    );
    let only_revoked = format!("@revoked * {}\n", text(&key));
    assert_eq!(judge(&only_revoked, "host", &other), NEW);
}

#[test]
fn a_line_that_is_not_an_entry_is_left_out() {
    let key = ed25519();
    let text = text(&key);
    for line in [
        format!("@cert-authority host {text}"),
        format!("#host {text}"),
        "host ssh-ed25519 not-base64".to_owned(),
        "host".to_owned(),
        format!("|1|salt {text}"),
    ] {
        assert_eq!(judge(&line, "host", &key), NEW, "{line}");
    }
}

fn read(file: &Path) -> String {
    fs::read_to_string(file).expect("read the file")
}

#[test]
fn a_new_entry_goes_on_a_line_of_its_own() {
    let directory = TempDir::new().expect("a temporary directory");
    let file = directory.path().join(".ssh").join("known_hosts");
    let key = ed25519();
    append(&file, "Host", &key, false).expect("the file is made");
    assert_eq!(read(&file), format!("host {}\n", text(&key)));
    let mode = |path: &Path| {
        let metadata = fs::metadata(path).expect("it exists");
        metadata.permissions().mode() & 0o777
    };
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(&directory.path().join(".ssh")), 0o700);
    fs::write(&file, "no line end").expect("write the file");
    append(&file, "[host]:1", &key, false).expect("the file is extended");
    assert_eq!(
        read(&file),
        format!("no line end\n[host]:1 {}\n", text(&key)),
    );
}

/// This is what a full disk leaves of an entry.
#[test]
fn a_part_of_an_entry_is_ignored_and_the_next_one_is_found() {
    let directory = TempDir::new().expect("a temporary directory");
    let file = directory.path().join("known_hosts");
    let key = ed25519();
    append(&file, "host", &key, false).expect("the file is made");
    let entry = read(&file);
    let key_is_complete = entry.trim_end().len();
    for length in 0..key_is_complete {
        let part = entry.get(..length).expect("the entry is ASCII");
        assert_eq!(judge(part, "host", &key), NEW, "{part}");
        fs::write(&file, part).expect("write the file");
        append(&file, "host", &key, false).expect("the file is extended");
        assert_eq!(judge(&read(&file), "host", &key), Verdict::Known, "{part}");
    }
}

#[test]
fn a_hashed_entry_is_found_and_does_not_show_the_name() {
    let directory = TempDir::new().expect("a temporary directory");
    let file = directory.path().join("known_hosts");
    let key = ed25519();
    append(&file, "Host.example.com", &key, true).expect("the file is made");
    append(&file, "host.example.com", &key, true).expect("the file is extended");
    let content = read(&file);
    assert!(!content.to_lowercase().contains("example"), "{content}");
    let mut lines = content.lines();
    assert_ne!(lines.next(), lines.next());
    assert_eq!(judge(&content, "host.example.COM", &key), Verdict::Known);
    assert_eq!(judge(&content, "example.com", &key), NEW);
}

/// The server picks the signature, and the key is the same for each of them.
#[test]
fn every_signature_of_a_known_rsa_key_counts_as_known() {
    let rsa = new_key(Algorithm::Rsa { hash: None });
    let directory = TempDir::new().expect("a temporary directory");
    let file = directory.path().join("known_hosts");
    append(&file, "host", &rsa, false).expect("the file is made");
    let known = KnownKeys::read(&[file], "host").expect("read the file");
    let hash = Some(russh::keys::HashAlg::Sha512);
    assert!(known.has_kind(&Algorithm::Rsa { hash }));
    assert!(!known.has_kind(&Algorithm::Ed25519));
    assert_eq!(known.judge(&rsa), Verdict::Known);
}
