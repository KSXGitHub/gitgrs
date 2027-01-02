/// No forge gives out a longer name, apart from GitLab, where nobody uses one.
const MOST_LETTERS: usize = 100;
/// How GitHub marks the account of a program.
const BOT: &str = "[bot]";

/// The account that a forge has made up an e-mail address for, so that somebody can hide their
/// own one. The address says which account it is.
///
/// The names are safe in a URL and as the name of a file, except for the brackets of a bot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ForgeAccount {
    GitHub {
        /// It is missing in an old address. It stays with its account, whereas a name can pass
        /// to somebody else.
        number: Option<u64>,
        name: String,
    },
    GitLab {
        number: u64,
        name: String,
    },
    Codeberg {
        name: String,
    },
}

impl ForgeAccount {
    /// Nothing for an address that another server, or nobody, has made up.
    #[must_use]
    pub fn of(email: &str) -> Option<Self> {
        let (local, domain) = email.rsplit_once('@')?;
        match domain.to_ascii_lowercase().as_str() {
            "users.noreply.github.com" => github(local),
            "users.noreply.gitlab.com" => gitlab(local),
            "noreply.codeberg.org" => Some(Self::Codeberg {
                name: plain_name(local)?,
            }),
            _ => None,
        }
    }

    /// The host of the forge.
    #[must_use]
    pub const fn host(&self) -> &'static str {
        match self {
            Self::GitHub { .. } => "github.com",
            Self::GitLab { .. } => "gitlab.com",
            Self::Codeberg { .. } => "codeberg.org",
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::GitHub { name, .. } | Self::GitLab { name, .. } | Self::Codeberg { name } => name,
        }
    }
}

/// `35870713+ada`, or only `ada` for an old account. A program has `[bot]` at the end.
fn github(local: &str) -> Option<ForgeAccount> {
    let (number, name) = match local.split_once('+') {
        Some((number, name)) => (Some(number.parse().ok()?), name),
        None => (None, local),
    };
    plain_name(name.strip_suffix(BOT).unwrap_or(name))?;
    let name = name.to_owned();
    Some(ForgeAccount::GitHub { number, name })
}

/// `116-ada`.
fn gitlab(local: &str) -> Option<ForgeAccount> {
    let (number, name) = local.split_once('-')?;
    let (number, name) = (number.parse().ok()?, plain_name(name)?);
    Some(ForgeAccount::GitLab { number, name })
}

/// A name that cannot be mistaken for a directory, such as `..`.
fn plain_name(text: &str) -> Option<String> {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);
    let is_name = text.len() <= MOST_LETTERS
        && text.starts_with(|first: char| first.is_ascii_alphanumeric())
        && text.chars().all(is_part);
    is_name.then(|| text.to_owned())
}

#[cfg(test)]
mod tests;
