use super::AuthorField;
use gitgrs_git::{Identity, Signature, Timestamp};
use pretty_assertions::assert_eq;

fn original() -> Signature {
    Signature {
        identity: Identity {
            name: b"Andr\xe9".into(),
            email: "andre@example.com".into(),
        },
        timestamp: Timestamp {
            seconds: 5,
            offset_seconds: 3600,
        },
    }
}

/// The name is not UTF-8, so what is on screen is not what git has to get.
#[test]
fn an_author_that_was_not_edited_is_left_to_git() {
    assert_eq!(AuthorField::new(original(), false).changed(), None);
}

#[test]
fn an_edited_author_keeps_the_date_of_an_earlier_commit_alone() {
    for is_dated in [true, false] {
        let mut field = AuthorField::new(original(), is_dated);
        field.name.text = " Ann ".to_owned();
        let signature = field.changed().expect("it was edited").signature();
        assert_eq!(signature.identity.to_string(), "Ann <andre@example.com>");
        let keeps_date = signature.timestamp == original().timestamp;
        assert_eq!(keeps_date, is_dated);
    }
}

#[test]
fn an_author_that_git_could_not_read_back_is_refused() {
    let mut field = AuthorField::new(original(), false);
    assert_eq!(field.problem(), None);
    field.name.text = "a <b".to_owned();
    assert!(field.problem().is_some());
    field.name.text = "  ".to_owned();
    assert!(field.problem().is_some());
}

#[test]
fn a_changed_address_leaves_the_bytes_of_the_name_alone() {
    let mut field = AuthorField::new(original(), false);
    field.email.text = "a@example.com".to_owned();
    let identity = field.changed().expect("it was edited").signature().identity;
    let Identity { name, email } = original().identity;
    assert_eq!(identity.name, name);
    assert_ne!(identity.email, email);
}
