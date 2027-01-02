use super::ForgeAccount;
use pretty_assertions::assert_eq;

/// The account of an address, as its host, its number and its name.
fn account(email: &str) -> Option<(&'static str, Option<u64>, String)> {
    let account = ForgeAccount::of(email)?;
    let number = match account {
        ForgeAccount::GitHub { number, .. } => number,
        ForgeAccount::GitLab { number, .. } => Some(number),
        ForgeAccount::Codeberg { .. } => None,
    };
    Some((account.host(), number, account.name().to_owned()))
}

#[test]
fn an_address_says_whose_it_is() {
    for (email, host, number, name) in [
        (
            "1815+Ada-L@users.noreply.github.com",
            "github.com",
            Some(1815),
            "Ada-L",
        ),
        ("1815@Users.NoReply.GitHub.com", "github.com", None, "1815"),
        (
            "1+ci[bot]@users.noreply.github.com",
            "github.com",
            Some(1),
            "ci[bot]",
        ),
        (
            "1815-ada-l.o_v@users.noreply.gitlab.com",
            "gitlab.com",
            Some(1815),
            "ada-l.o_v",
        ),
        ("Ada.L@noreply.codeberg.org", "codeberg.org", None, "Ada.L"),
    ] {
        let expected = (host, number, name.to_owned());
        assert_eq!(account(email), Some(expected), "{email}");
    }
}

#[test]
fn another_address_says_nothing() {
    for email in [
        "",
        "ada",
        "ada@example.com",
        "ada@github.com",
        "1+ada@evil-users.noreply.github.com",
        "1+ada@users.noreply.github.com.example.com",
        "1-ada@users.noreply.git.example.com",
        "1+../evil@users.noreply.github.com",
        "x+ada@users.noreply.github.com",
        "ada@users.noreply.gitlab.com",
        "ada[bot]@noreply.codeberg.org",
    ] {
        assert_eq!(account(email), None, "{email}");
    }
}
