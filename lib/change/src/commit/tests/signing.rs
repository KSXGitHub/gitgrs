use super::{amend, raw, request, run, stage};
use crate::{ChangeError, CommitRequest, Signing, testing::new_fixture};
use command_extra::CommandExtra;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
};

/// A program in the place of `gpg`, which prints the key and how long the text is.
const PROGRAM: &str = r#"#!/bin/sh
for argument; do key=$argument; done
echo "-----BEGIN PGP SIGNATURE-----"
echo "$key $(wc -c)"
echo "-----END PGP SIGNATURE-----"
echo "[GNUPG:] SIG_CREATED D" >&2
"#;

fn with_program(script: &str) -> Fixture {
    let fixture = new_fixture();
    fixture.write("signer", script);
    let path = fixture.join("signer");
    fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
    fixture.git(["config", "gpg.program", path.to_str().unwrap()]);
    fixture.git(["config", "user.signingKey", "KEY"]);
    stage(&fixture, "a", "1");
    fixture
}

fn signed(message: &str) -> CommitRequest {
    CommitRequest {
        signing: Signing::Always,
        ..request(message)
    }
}

/// The key of the signature, after a check that it is over the commit without it.
fn signature(fixture: &Fixture) -> Option<String> {
    let raw = raw(fixture, "HEAD");
    let (before, rest) = raw.split_once("gpgsig ")?;
    let (signature, after) = rest.split_once("-----END PGP SIGNATURE-----\n")?;
    let line = signature.lines().nth(1)?;
    let length = [before, "\n", after.trim_start_matches(" \n")]
        .concat()
        .len();
    let (key, signed) = line.trim().split_once(' ')?;
    assert_eq!(signed, length.to_string(), "{raw}");
    Some(key.to_owned())
}

#[test]
fn a_commit_is_signed_when_the_request_or_the_configuration_says_so() {
    let fixture = with_program(PROGRAM);
    run(&fixture, &request("plain")).unwrap();
    assert_eq!(signature(&fixture), None);
    stage(&fixture, "a", "2");
    run(&fixture, &signed("asked")).unwrap();
    assert_eq!(signature(&fixture).as_deref(), Some("KEY"));
    fixture.git(["config", "commit.gpgSign", "true"]);
    run(&fixture, &amend(&fixture, "configured")).unwrap();
    assert_eq!(signature(&fixture).as_deref(), Some("KEY"));
    let never = CommitRequest {
        signing: Signing::Never,
        ..amend(&fixture, "never")
    };
    run(&fixture, &never).unwrap();
    assert_eq!(signature(&fixture), None);
}

#[test]
fn a_signer_that_fails_is_quoted_and_stops_the_commit() {
    let fixture = with_program("#!/bin/sh\ncat > /dev/null\necho 'no secret key' >&2\nexit 2\n");
    let outcome = run(&fixture, &signed("subject"));
    assert!(
        matches!(&outcome, Err(ChangeError::Signing(text)) if text == "no secret key"),
        "{outcome:?}",
    );
    assert!(!fixture.join(".git/refs/heads/main").exists());
}

#[test]
fn a_signer_that_is_missing_is_named() {
    let fixture = with_program(PROGRAM);
    fixture.git(["config", "gpg.program", "/nonexistent/signer"]);
    let Err(ChangeError::Signing(text)) = run(&fixture, &signed("subject")) else {
        panic!("a commit without a signature");
    };
    assert!(!text.is_empty());
}

/// The process of the tests runs in another directory than the repository.
#[test]
fn the_program_runs_at_the_root_of_the_working_directory_as_with_git() {
    let fixture = with_program(&format!("{PROGRAM}pwd -P > directory\n"));
    fixture.git(["config", "gpg.program", "./signer"]);
    run(&fixture, &signed("subject")).unwrap();
    let directory = String::from_utf8(fixture.read("directory")).unwrap();
    let root = fixture.path().canonicalize().unwrap();
    assert_eq!(directory.trim_end(), root.to_str().unwrap());
    assert_eq!(signature(&fixture).as_deref(), Some("KEY"));
    fixture.git([
        "commit",
        "--quiet",
        "--allow-empty",
        "--gpg-sign",
        "--message=git",
    ]);
    assert_eq!(fixture.read("directory"), directory.as_bytes());
}

#[test]
fn the_signature_of_ssh_is_one_that_git_accepts() {
    let fixture = with_program(PROGRAM);
    let key = fixture.join("key");
    let keygen = std::process::Command::new("ssh-keygen")
        .with_args(["-q", "-t", "ed25519", "-N", "", "-C", "", "-f"])
        .with_arg(&key)
        .status();
    if !keygen.is_ok_and(|status| status.success()) {
        return;
    }
    let public = String::from_utf8(fixture.read("key.pub")).unwrap();
    fixture.write("signers", format!("author@example.com {public}"));
    let signers = fixture.join("signers");
    fixture.git([
        "config",
        "gpg.ssh.allowedSignersFile",
        signers.to_str().unwrap(),
    ]);
    fixture.git(["config", "gpg.format", "ssh"]);
    fixture.git(["config", "gpg.ssh.program", "ssh-keygen"]);
    fixture.git(["config", "user.signingKey", key.to_str().unwrap()]);
    run(&fixture, &signed("subject")).unwrap();
    fixture.git(["verify-commit", "HEAD"]);
    fixture.git(["config", "user.signingKey", "key"]);
    let relative = CommitRequest {
        signing: Signing::Always,
        ..amend(&fixture, "relative")
    };
    run(&fixture, &relative).unwrap();
    fixture.git(["verify-commit", "HEAD"]);
}
