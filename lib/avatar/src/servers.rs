use crate::{
    fetch::{Answer, FetchError, fetch, fetch_file},
    key::Account,
    take::take_while,
};
use serde::Deserialize;

/// How wide and high a picture should be. It is drawn smaller, except on a dense screen.
const SIDE: u32 = 128;
/// The names of Gravatar that GitLab refers to.
const GRAVATARS: [&str; 2] = [
    "https://secure.gravatar.com/avatar/",
    "https://www.gravatar.com/avatar/",
];

/// The only servers that are ever asked. What they refer to is fetched from these as well,
/// or not at all.
#[derive(Clone, Debug)]
pub(crate) struct Servers {
    pub(crate) gravatar: String,
    pub(crate) github: String,
    pub(crate) gitlab: String,
    pub(crate) codeberg: String,
}

/// What GitLab says about one of its users, as far as it matters here.
#[derive(Deserialize)]
struct User {
    id: u64,
    avatar_url: Option<String>,
}

impl Servers {
    pub(crate) fn real() -> Self {
        Self {
            gravatar: "https://www.gravatar.com".to_owned(),
            github: "https://avatars.githubusercontent.com".to_owned(),
            gitlab: "https://gitlab.com".to_owned(),
            codeberg: "https://codeberg.org".to_owned(),
        }
    }

    /// One server in the place of all of them.
    pub(crate) fn all_at(server: String) -> Self {
        Self {
            gravatar: server.clone(),
            github: server.clone(),
            gitlab: server.clone(),
            codeberg: server,
        }
    }

    pub(crate) fn find(&self, account: &Account) -> Result<Option<Vec<u8>>, FetchError> {
        let github = &self.github;
        match account {
            Account::Gravatar(hash) => self.find_at_gravatar(hash),
            Account::GitHubNumber(number) => fetch_file(&format!("{github}/u/{number}?s={SIDE}")),
            Account::GitHubName(name) => {
                let name = name.replace('[', "%5B").replace(']', "%5D");
                fetch_file(&format!("{github}/{name}?s={SIDE}"))
            }
            Account::GitLab { number, name } => self.find_at_gitlab(*number, name),
            Account::Codeberg(name) => self.find_at_codeberg(name),
        }
    }

    fn find_at_gravatar(&self, hash: &str) -> Result<Option<Vec<u8>>, FetchError> {
        let server = &self.gravatar;
        fetch_file(&format!("{server}/avatar/{hash}?s={SIDE}&d=404"))
    }

    /// GitLab looks up a name for everybody, but a number only for its users.
    fn find_at_gitlab(&self, number: u64, name: &str) -> Result<Option<Vec<u8>>, FetchError> {
        let server = &self.gitlab;
        let Some(users) = fetch_file(&format!("{server}/api/v4/users?username={name}"))? else {
            return Ok(None);
        };
        let users = serde_json::from_slice::<Vec<User>>(&users);
        let users = users.map_err(|_| FetchError::Unreadable)?;
        // The name may have passed to somebody else.
        let user = users.into_iter().find(|user| user.id == number);
        let Some(url) = user.and_then(|user| user.avatar_url) else {
            return Ok(None);
        };
        if let Some(hash) = gravatar_hash(&url) {
            return self.find_at_gravatar(hash);
        }
        match path_below(&url, server, "/uploads/") {
            Some(path) => fetch_file(&format!("{server}{path}?width={SIDE}")),
            None => Ok(None),
        }
    }

    /// Codeberg answers with the place of the picture.
    fn find_at_codeberg(&self, name: &str) -> Result<Option<Vec<u8>>, FetchError> {
        let server = &self.codeberg;
        let place = match fetch(&format!("{server}/user/avatar/{name}/{SIDE}"))? {
            Answer::File(picture) => return Ok(Some(picture)),
            Answer::Missing => return Ok(None),
            Answer::Elsewhere { place, .. } => place,
        };
        match path_below(&place, server, "/avatars/") {
            Some(path) => fetch_file(&format!("{server}{path}?size={SIDE}")),
            None => Ok(None),
        }
    }
}

/// The hash in a URL of Gravatar. The rest of it would ask for a pattern in the place of
/// a picture that is missing.
fn gravatar_hash(url: &str) -> Option<&str> {
    let mut urls = GRAVATARS.iter();
    let rest = urls.find_map(|server| url.strip_prefix(server))?;
    let (hash, rest) = take_while(rest, |letter| letter.is_ascii_hexdigit())?;
    (rest.is_empty() || rest.starts_with('?')).then_some(hash)
}

/// The path in a URL of `server`, or in one without a server, if it is below `directory`.
/// What the URL asks for after the path is left out, such as `?v=1798859206` at GitLab.
fn path_below<'url>(url: &'url str, server: &str, directory: &str) -> Option<&'url str> {
    let path = url.strip_prefix(server).unwrap_or(url);
    let path = path.split('?').next().unwrap_or_default();
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.~%/".contains(letter);
    let is_below = path.starts_with(directory) && path.chars().all(is_plain);
    let goes_up = path.split('/').any(|part| part.contains(".."));
    (is_below && !goes_up).then_some(path)
}

#[cfg(test)]
mod tests;
