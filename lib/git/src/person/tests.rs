use super::configured;
use crate::{Identity, MissingIdentity, MissingPart, Repository, Role, Signature, Timestamp};
use gitgrs_fixture::Fixture;
use gitgrs_host::{Clock, EnvVar};
use pretty_assertions::{assert_eq, assert_ne};
use std::{
    ffi::OsString,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[test]
fn timestamps_are_ordered_by_instant_rather_than_by_clock() {
    let at = |seconds, offset_seconds| Timestamp {
        seconds,
        offset_seconds,
    };
    assert!(at(10, 25_200) < at(11, -3_600));
    assert!(at(10, 0) < at(10, 1));
}

#[test]
fn a_signature_is_read_from_its_raw_form() {
    let raw = gix::actor::SignatureRef {
        name: " Nguyễn Văn A ".into(),
        email: "a@example.com ".into(),
        time: "1700000000 +0700",
    };
    let signature = Signature {
        identity: Identity {
            name: "Nguyễn Văn A".into(),
            email: "a@example.com".into(),
        },
        timestamp: Timestamp {
            seconds: 1_700_000_000,
            offset_seconds: 25_200,
        },
    };
    assert_eq!(Signature::from(raw), signature);
    assert_eq!(signature.to_string(), "Nguyễn Văn A <a@example.com>");
    let written = gix::actor::Signature::from(&signature);
    let mut bytes = Vec::new();
    written.write_to(&mut bytes).expect("write to memory");
    let expected = "Nguyễn Văn A <a@example.com> 1700000000 +0700";
    assert_eq!(String::from_utf8(bytes).expect("it is text"), expected);
}

#[test]
fn a_date_git_cannot_read_becomes_the_epoch() {
    let raw = gix::actor::SignatureRef {
        time: "yesterday",
        ..Default::default()
    };
    assert_eq!(Signature::from(raw).timestamp, Timestamp::default());
}

/// A computer whose clock stands still, and where nothing sets a date for a commit.
struct StoppedClock;
impl Clock for StoppedClock {
    fn now() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_234_567)
    }
}
impl EnvVar for StoppedClock {
    fn var_os(_: &str) -> Option<OsString> {
        None
    }
}

#[test]
fn a_signature_is_dated_now_even_if_the_repository_was_opened_long_ago() {
    let fixture = Fixture::new();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    for role in [Role::Author, Role::Committer] {
        let signature = repository.signature_on::<StoppedClock>(role);
        let signature = signature
            .expect("read the configuration")
            .expect("the fixture configures an identity");
        assert_eq!(
            signature.identity.to_string(),
            "A U Thor <author@example.com>",
        );
        assert_eq!(signature.timestamp.seconds, 1_234_567);
    }
}

#[test]
fn a_date_of_the_environment_goes_before_the_clock() {
    struct AuthorHasADate;
    impl Clock for AuthorHasADate {
        fn now() -> SystemTime {
            StoppedClock::now()
        }
    }
    impl EnvVar for AuthorHasADate {
        fn var_os(name: &str) -> Option<OsString> {
            (name == "GIT_AUTHOR_DATE").then(|| "read by gix".into())
        }
    }
    let fixture = Fixture::new();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let date_of = |role| {
        let signature = repository.signature_on::<AuthorHasADate>(role);
        let signature = signature.expect("read the configuration");
        signature.expect("an identity").timestamp.seconds
    };
    assert_ne!(date_of(Role::Author), 1_234_567);
    assert_eq!(date_of(Role::Committer), 1_234_567);
}

#[test]
fn a_clock_that_runs_before_the_epoch_says_that_it_is_the_epoch() {
    struct WrongCentury;
    impl Clock for WrongCentury {
        fn now() -> SystemTime {
            UNIX_EPOCH - Duration::from_secs(1)
        }
    }
    let now = Timestamp::now_on::<WrongCentury>(25_200);
    let expected = Timestamp {
        seconds: 0,
        offset_seconds: 25_200,
    };
    assert_eq!(now, expected);
}

#[test]
fn an_empty_identity_is_missing() {
    let fixture = Fixture::new();
    fixture.git(["config", "user.name", " "]);
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let missing = repository
        .signature(Role::Committer)
        .expect("read the configuration");
    let expected = MissingIdentity {
        role: Role::Committer,
        part: MissingPart::Name,
    };
    assert_eq!(missing, Err(expected));
    assert_eq!(expected.to_string(), "the committer has no name");
}

/// Check that the identity is the one that `git var` prints.
fn assert_like_git(fixture: &Fixture, role: Role) {
    let variable = match role {
        Role::Author => "GIT_AUTHOR_IDENT",
        Role::Committer => "GIT_COMMITTER_IDENT",
    };
    let expected = fixture.git(["var", variable]);
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let signature = repository.signature(role).expect("read the configuration");
    let identity = signature.expect("an identity").identity.to_string();
    assert!(
        expected.starts_with(&format!("{identity} ")),
        "{identity}: {expected}",
    );
}

#[test]
fn an_identity_loses_the_characters_that_git_leaves_out() {
    for name in [
        "John <J> Smith",
        ".John J., ",
        r#""John""#,
        "'x' y'",
        r"a\b\",
        " :;,. Zoë .",
        "A\nB",
        "(J) -",
        "\u{1}J\tK\u{2}",
        "J #1!",
    ] {
        for (key, role) in [("user", Role::Author), ("committer", Role::Committer)] {
            let fixture = Fixture::new();
            fixture.git(["config", &format!("{key}.name"), name]);
            fixture.git(["config", &format!("{key}.email"), "<j>@example.com,"]);
            assert_like_git(&fixture, role);
            assert_like_git(&fixture, Role::Committer);
        }
    }
}

#[test]
fn a_name_without_anything_else_is_missing() {
    let fixture = Fixture::new();
    fixture.git(["config", "user.name", "<>"]);
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let missing = repository
        .signature(Role::Author)
        .expect("read the configuration");
    assert_eq!(
        missing.map_err(|missing| missing.part),
        Err(MissingPart::Name),
    );
}

/// The library reads only the configuration of the repository here, and not that of whoever
/// runs the tests.
#[test]
fn only_the_part_that_is_missing_is_named() {
    for (removed, expected) in [
        (&["user.email"][..], MissingPart::Email),
        (&["user.name"], MissingPart::Name),
        (&["user.name", "user.email"], MissingPart::Both),
    ] {
        let fixture = Fixture::new();
        for key in removed {
            fixture.git(["config", "--unset", key]);
        }
        let options = gix::open::Options::isolated();
        let local = gix::open_opts(fixture.path(), options).expect("open the repository");
        for role in [Role::Author, Role::Committer] {
            let signature = configured(&local, role).expect("read the configuration");
            assert_eq!(MissingPart::of(&signature.identity), Some(expected));
        }
    }
}
