use derive_more::Display;
use gitgrs_text::ForgeAccount;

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
        let (_, domain) = email.rsplit_once('@').unwrap_or((&email, ""));
        // Anybody can write any domain into a commit. None but a few forges are ever asked.
        let account = match ForgeAccount::of(&email) {
            Some(account) => Some(account.into()),
            None if is_made_up(domain) || email.is_empty() => None,
            None => Some(Account::Gravatar(format!("{:x}", md5::compute(&email)))),
        };
        account.map(Self)
    }
}

impl From<ForgeAccount> for Account {
    fn from(account: ForgeAccount) -> Self {
        match account {
            ForgeAccount::GitHub {
                number: Some(number),
                ..
            } => Self::GitHubNumber(number),
            ForgeAccount::GitHub { number: None, name } => Self::GitHubName(name),
            ForgeAccount::GitLab { number, name } => Self::GitLab { number, name },
            ForgeAccount::Codeberg { name } => Self::Codeberg(name),
        }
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

#[cfg(test)]
mod tests;
