use crate::take::{take_number, take_while};
use derive_more::Display;

/// No forge gives out a longer name, apart from GitLab, where nobody uses one.
const MOST_LETTERS: usize = 100;

/// What the picture of a person is called. It is the same for every way to write their
/// e-mail address.
#[derive(Clone, Debug, Display, Eq, Hash, PartialEq)]
pub struct AvatarKey(pub(crate) Account);

/// Where a person has their picture, and as whom. The text is the name of the copy.
///
/// The names are safe in a URL and as the name of a file, except for the brackets of a
/// bot.
#[derive(Clone, Debug, Display, Eq, Hash, PartialEq)]
pub(crate) enum Account {
    /// The MD5 of their address.
    Gravatar(String),
    /// A number stays with its account, whereas a name can pass to somebody else.
    #[display("github-number-{_0}")]
    GitHubNumber(u64),
    #[display("github-name-{_0}")]
    GitHubName(String),
    #[display("gitlab-{number}-{name}")]
    GitLab { number: u64, name: String },
    #[display("codeberg-{_0}")]
    Codeberg(String),
}

/// Who is asked for a picture.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Service {
    Gravatar,
    GitHub,
    GitLab,
    Codeberg,
}

impl AvatarKey {
    /// Nothing for an empty address, and for one that a forge made up without saying
    /// whose picture to show.
    #[must_use]
    pub fn of(email: &str) -> Option<Self> {
        let email = email.trim().to_lowercase();
        let (local, domain) = email.rsplit_once('@').unwrap_or((&email, ""));
        // Anybody can write any domain into a commit. None but these few are ever asked.
        let account = match domain {
            "users.noreply.github.com" => github(local),
            "users.noreply.gitlab.com" => gitlab(local),
            "noreply.codeberg.org" => codeberg(local),
            _ if is_made_up(domain) || email.is_empty() => None,
            _ => Some(Account::Gravatar(format!("{:x}", md5::compute(&email)))),
        };
        account.map(Self)
    }
}

impl Account {
    pub(crate) fn service(&self) -> Service {
        match self {
            Self::Gravatar(_) => Service::Gravatar,
            Self::GitHubNumber(_) | Self::GitHubName(_) => Service::GitHub,
            Self::GitLab { .. } => Service::GitLab,
            Self::Codeberg(_) => Service::Codeberg,
        }
    }
}

/// Whether a forge hands out addresses of this domain that receive no mail. Gravatar asks
/// for a confirmation by mail, so that none of them has a picture there.
fn is_made_up(domain: &str) -> bool {
    domain.starts_with("noreply.") || domain.starts_with("users.noreply.")
}

/// `35870713+ada`, or only `ada` for an old account.
fn github(local: &str) -> Option<Account> {
    let Some((number, rest)) = take_number_before(local, '+') else {
        let (name, rest) = take_github_name(local)?;
        return rest
            .is_empty()
            .then(|| Account::GitHubName(name.to_owned()));
    };
    let (_, rest) = take_github_name(rest)?;
    rest.is_empty().then_some(Account::GitHubNumber(number))
}

/// `116-ada`.
fn gitlab(local: &str) -> Option<Account> {
    let (number, rest) = take_number_before(local, '-')?;
    let (name, rest) = take_name(rest)?;
    let name = name.to_owned();
    rest.is_empty().then_some(Account::GitLab { number, name })
}

/// `ada`.
fn codeberg(local: &str) -> Option<Account> {
    let (name, rest) = take_name(local)?;
    rest.is_empty().then(|| Account::Codeberg(name.to_owned()))
}

fn take_number_before(input: &str, separator: char) -> Option<(u64, &str)> {
    let (number, rest) = take_number(input)?;
    Some((number, rest.strip_prefix(separator)?))
}

/// A name that may end with `[bot]`.
fn take_github_name(input: &str) -> Option<(&str, &str)> {
    let (_, rest) = take_name(input)?;
    let rest = rest.strip_prefix("[bot]").unwrap_or(rest);
    Some((input.strip_suffix(rest)?, rest))
}

/// A name that cannot be mistaken for a directory, such as `..`.
fn take_name(input: &str) -> Option<(&str, &str)> {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);
    take_while(input, is_part).filter(|(name, _)| {
        name.len() <= MOST_LETTERS && name.starts_with(|first: char| first.is_ascii_alphanumeric())
    })
}

#[cfg(test)]
mod tests;
