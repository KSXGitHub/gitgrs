use super::{Account, AvatarKey, Service};
use pretty_assertions::assert_eq;

fn account(email: &str) -> Option<Account> {
    AvatarKey::of(email).map(|key| key.0)
}

/// The example is the one in the documentation of the service.
#[test]
fn an_address_has_one_key_however_it_is_written() {
    let key = AvatarKey::of(" MyEmailAddress@example.com ").expect("name a picture");
    assert_eq!(key.to_string(), "0bc83cb571cd1c50ba6f3e8a78ef1346");
    assert_eq!(AvatarKey::of("myemailaddress@example.com"), Some(key));
    assert_eq!(AvatarKey::of("  "), None);
}

#[test]
fn the_number_of_an_account_goes_before_its_name() {
    let number = |number| Some(Account::GitHubNumber(number));
    let name = |name: &str| Some(Account::GitHubName(name.to_owned()));
    let cases = [
        ("35870713+bartschriever", number(35_870_713)),
        ("49699333+dependabot[bot]", number(49_699_333)),
        ("Ada-Lovelace", name("ada-lovelace")),
        ("dependabot[bot]", name("dependabot[bot]")),
        ("1815", name("1815")),
    ];
    for (local, expected) in cases {
        let found = account(&format!("{local}@users.noreply.github.com"));
        assert_eq!(found, expected, "{local}");
    }
}

#[test]
fn gitlab_gives_both_and_codeberg_only_a_name() {
    let (number, name) = (1815, "ada-l.o_v".to_owned());
    assert_eq!(
        account("1815-ada-l.o_v@users.noreply.gitlab.com"),
        Some(Account::GitLab { number, name }),
    );
    assert_eq!(
        account("Ada.L@noreply.codeberg.org"),
        Some(Account::Codeberg("ada.l".to_owned())),
    );
}

#[test]
fn what_is_no_account_is_not_looked_up() {
    let long = "a".repeat(101);
    let long = long.as_str();
    let github = [
        "",
        "..",
        "../u",
        "a/b",
        "a?s=1",
        "a%2fb",
        "khải",
        "1+",
        "1+a+b",
        "+a",
        "1+..",
        "a[bot]b",
        "[bot]",
        "a b",
        "99999999999999999999+a",
        long,
    ];
    for local in github {
        let email = format!("{local}@users.noreply.github.com");
        assert_eq!(account(&email), None, "{email}");
    }
    for local in ["", "ada", "1-", "1", "1+ada", "1-ada&id=2", "1-.."] {
        let email = format!("{local}@users.noreply.gitlab.com");
        assert_eq!(account(&email), None, "{email}");
    }
    for local in ["", "..", "a/b", "a+b", "ada[bot]"] {
        let email = format!("{local}@noreply.codeberg.org");
        assert_eq!(account(&email), None, "{email}");
    }
}

#[test]
fn an_address_that_receives_no_mail_is_not_looked_up_at_gravatar() {
    let emails = [
        "1+ada@noreply.gitea.com",
        "ada@noreply.git.example.com",
        "1-ada@users.noreply.git.example.com",
        "1+ada@users.noreply.github.com.example.com",
        "project_1_bot@noreply.gitlab.com",
    ];
    for email in emails {
        assert_eq!(account(email), None, "{email}");
    }
}

#[test]
fn a_domain_that_only_looks_like_a_forge_is_an_ordinary_one() {
    let emails = [
        "1+ada@evil-users.noreply.github.com",
        "ada@github.com",
        "users.noreply.github.com",
    ];
    for email in emails {
        let found = account(email).map(|account| account.service());
        assert_eq!(found, Some(Service::Gravatar), "{email}");
    }
}

#[test]
fn no_two_accounts_share_a_copy() {
    let emails = [
        "ada@example.com",
        "1+ada@users.noreply.github.com",
        "1@users.noreply.github.com",
        "1-ada@users.noreply.gitlab.com",
        "1-bob@users.noreply.gitlab.com",
        "1@noreply.codeberg.org",
    ];
    let keys = emails.map(|email| AvatarKey::of(email).expect("name a picture").to_string());
    let expected = [
        "3e3417d7ef77d5932a6734b916515ed5",
        "github-number-1",
        "github-name-1",
        "gitlab-1-ada",
        "gitlab-1-bob",
        "codeberg-1",
    ];
    assert_eq!(keys, expected);
}
