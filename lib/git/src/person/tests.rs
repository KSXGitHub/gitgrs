use crate::{Identity, MissingIdentity, Repository, Role, Signature, Timestamp};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::time::{SystemTime, UNIX_EPOCH};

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
}

#[test]
fn a_date_git_cannot_read_becomes_the_epoch() {
    let raw = gix::actor::SignatureRef {
        time: "yesterday",
        ..Default::default()
    };
    assert_eq!(Signature::from(raw).timestamp, Timestamp::default());
}

#[test]
fn the_configured_identity_is_dated_now() {
    let fixture = Fixture::new();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("after 1970")
        .as_secs();
    let signature = repository
        .signature(Role::Author)
        .expect("read the configuration")
        .expect("the fixture configures an author");
    assert_eq!(
        signature.identity.to_string(),
        "A U Thor <author@example.com>",
    );
    assert!(signature.timestamp.seconds >= before.try_into().expect("in range"));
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
        has_name: false,
        has_email: true,
    };
    assert_eq!(missing, Err(expected));
    assert_eq!(expected.to_string(), "the committer has no name");
}
