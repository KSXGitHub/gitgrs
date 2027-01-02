use crate::{Account, Login, Place};
use pretty_assertions::assert_eq;

#[test]
fn a_login_is_a_word_that_a_url_can_hold() {
    for name in [
        "web-flow",
        "a",
        "_a",
        "Ada.Lovelace_9",
        "user_company",
        "dependabot[bot]",
    ] {
        assert!(Login::new(name).is_some(), "{name}");
    }
    let long = "a".repeat(256);
    for name in [
        "", ".", "..", "-", "a/b", "a b", "a?b", "a#b", "a%2e", "é", "a\n", "[bot]", "a[bot]b",
        &long,
    ] {
        assert_eq!(Login::new(name), None, "{name}");
    }
}

#[test]
fn a_profile_is_on_the_host_of_the_repository() {
    for (host, port, login, expected) in [
        ("github.com", None, "ada", "https://github.com/ada"),
        ("github.com", None, "ci[bot]", "https://github.com/apps/ci"),
        (
            "Git.Example.com",
            Some(8443),
            "ada",
            "https://git.example.com:8443/ada",
        ),
        ("::1", Some(443), "ada", "https://[::1]/ada"),
    ] {
        let place = Place::new(true, host, port, "a/b").expect("a repository");
        let account = Account::at(&place, Login::new(login).expect("a login"));
        assert_eq!(account.profile(), expected);
    }
}

#[test]
fn an_address_names_an_account_only_at_its_own_forge() {
    let named = |email, host| {
        let place = Place::new(true, host, None, "a/b").expect("a repository");
        let account = Account::named_by(email, &place)?;
        Some(account.profile().to_owned())
    };
    let bot = "1+ci[bot]@users.noreply.github.com";
    for (email, host, expected) in [
        (bot, "github.com", "https://github.com/apps/ci"),
        (
            "1-ada@users.noreply.gitlab.com",
            "gitlab.com",
            "https://gitlab.com/ada",
        ),
        (
            "Ada@noreply.codeberg.org",
            "codeberg.org",
            "https://codeberg.org/Ada",
        ),
    ] {
        assert_eq!(named(email, host).as_deref(), Some(expected));
        assert_eq!(named(email, "git.example.com"), None);
    }
    assert_eq!(named(bot, "gitlab.com"), None);
    assert_eq!(named("ada@example.com", "github.com"), None);
}
