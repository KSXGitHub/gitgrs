//! Gitea and Forgejo, which answer in the same way.

use crate::{Answer, AskError, Question, Role, client::Client};
use serde::Deserialize;

/// An account, which is `null` or has no name if there is none.
#[derive(Deserialize)]
pub(crate) struct User {
    pub(crate) login: Option<String>,
}

#[derive(Deserialize)]
struct Commit {
    author: Option<User>,
    committer: Option<User>,
}

pub(crate) fn ask(question: Question<'_>, client: &Client<'_>) -> Result<Answer, AskError> {
    let place = question.place;
    let Some(repository) = place.owner_and_name() else {
        return Ok(Answer::NoRepository);
    };
    let origin = place.origin();
    let repository = format!("/api/v1/repos/{repository}");
    let hash = question.commit;
    let path = format!("{repository}/git/commits/{hash}?stat=false&verification=false&files=false");
    let reply = client.get(&origin, path)?;
    match reply.status {
        200 => {
            let commit: Commit = reply.read()?;
            let user = match question.role {
                Role::Author => commit.author,
                Role::Committer => commit.committer,
            };
            Ok(Answer::of(place, user.and_then(|user| user.login)))
        }
        // The same is said about a missing repository and about a missing commit.
        404 => match client.get(&origin, repository)?.status {
            200 => Ok(Answer::NoCommit),
            _ => Ok(Answer::NoRepository),
        },
        _ => Err(reply.refusal()),
    }
}
