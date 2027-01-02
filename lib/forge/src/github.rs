//! GitHub, and GitHub Enterprise on a server of its own.

use crate::{
    Answer, AskError, Place, Question, Role, client::Client, gitea::User, kind::GITHUB,
    place::ESCAPED,
};
use percent_encoding::utf8_percent_encode;
use serde::Deserialize;

#[derive(Deserialize)]
struct Commit {
    author: Option<User>,
    committer: Option<User>,
}

/// What GitHub found.
#[derive(Deserialize)]
struct Findings {
    items: Vec<Finding>,
}

#[derive(Deserialize)]
struct Finding {
    author: Option<User>,
    commit: Written,
}

/// What git has written into a commit.
#[derive(Deserialize)]
struct Written {
    author: Writer,
}

#[derive(Deserialize)]
struct Writer {
    email: String,
}

/// The server that answers programs, and what its paths begin with. That of github.com is given.
fn interface(place: &Place, github: &str) -> (String, &'static str) {
    if place.host() == GITHUB {
        (github.to_owned(), "")
    } else {
        (place.origin(), "/api/v3")
    }
}

pub(crate) fn ask(
    question: Question<'_>,
    github: &str,
    client: &Client<'_>,
) -> Result<Answer, AskError> {
    let Question {
        place,
        commit,
        role,
    } = question;
    let Some(repository) = place.owner_and_name() else {
        return Ok(Answer::NoRepository);
    };
    let (origin, root) = interface(place, github);
    // The files come in pages, and none of them is needed.
    let path = format!("{root}/repos/{repository}/commits/{commit}?per_page=1");
    let reply = client.get(&origin, path)?;
    match reply.status {
        200 => {
            let commit: Commit = reply.read()?;
            let user = match role {
                Role::Author => commit.author,
                Role::Committer => commit.committer,
            };
            Ok(Answer::of(place, user.and_then(|user| user.login)))
        }
        404 => Ok(Answer::NoRepository),
        // The repository has no commit at all, or not this one.
        409 | 422 => Ok(Answer::NoCommit),
        _ => Err(reply.refusal()),
    }
}

/// Look for a commit of an author on github.com. Nothing if GitHub does not want to.
pub(crate) fn search(
    place: &Place,
    email: &str,
    github: &str,
    client: &Client<'_>,
) -> Result<Option<Answer>, AskError> {
    let address = utf8_percent_encode(email, ESCAPED);
    let path = format!("/search/commits?q=author-email:{address}&per_page=1");
    let reply = client.get(github, path)?;
    match reply.status {
        200 => {
            let Findings { items } = reply.read()?;
            let mut items = items.into_iter();
            // The search may take a similar address for the same one.
            let found = items.find(|item| item.commit.author.email.eq_ignore_ascii_case(email));
            let user = found.and_then(|found| found.author);
            Ok(Some(Answer::of(place, user.and_then(|user| user.login))))
        }
        401 | 403 | 422 => Ok(None),
        _ => Err(reply.refusal()),
    }
}

#[cfg(test)]
mod tests;
