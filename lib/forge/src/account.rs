use crate::{Answer, Place};
use derive_more::Display;
use gitgrs_text::ForgeAccount;

/// Longer than any forge allows.
const LONGEST_LOGIN: usize = 255;
/// How GitHub marks the account of a program.
const BOT: &str = "[bot]";

/// The name of an account, which can be part of a URL as it is.
#[derive(Clone, Debug, Display, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Login(String);

impl Login {
    /// Nothing for a name that no forge gives to an account.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Option<Self> {
        let name = name.into();
        let plain = name.strip_suffix(BOT).unwrap_or(&name);
        let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
        let is_login = plain.len() <= LONGEST_LOGIN
            && plain.bytes().next().is_some_and(is_word)
            && plain
                .bytes()
                .all(|byte| is_word(byte) || matches!(byte, b'-' | b'.'));
        is_login.then_some(Self(name))
    }
}

/// An account on a forge.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Account {
    /// The host of the forge, and the port if it is an unusual one.
    pub host: String,
    pub login: Login,
    profile: String,
}

impl Account {
    /// The page about the account. It is on the host of the repository, whatever the forge says.
    #[must_use]
    pub fn profile(&self) -> &str {
        &self.profile
    }

    /// The account that an e-mail address names, if the forge of a place has made it up.
    /// Nobody is asked.
    #[must_use]
    pub fn named_by(email: &str, place: &Place) -> Option<Self> {
        let account = ForgeAccount::of(email).filter(|account| account.host() == place.host())?;
        Some(Self::at(place, Login::new(account.name())?))
    }

    pub(crate) fn at(place: &Place, login: Login) -> Self {
        let Login(name) = &login;
        let page = match name.strip_suffix(BOT) {
            Some(program) => format!("apps/{program}"),
            None => name.clone(),
        };
        Self {
            host: place.authority(),
            profile: format!("{}/{page}", place.origin()),
            login,
        }
    }
}

impl Answer {
    /// What a forge says by naming an account, or by naming none.
    pub(crate) fn of(place: &Place, login: Option<String>) -> Self {
        let login = login.and_then(Login::new);
        match login {
            Some(login) => Self::Account(Account::at(place, login)),
            None => Self::Nobody,
        }
    }
}

#[cfg(test)]
mod tests;
