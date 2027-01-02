use crate::{
    AskError, Place,
    client::{Client, Reply},
    gitlab::GRAPHQL,
};
use serde_json::Value;

pub(crate) const GITHUB: &str = "github.com";
const GITLAB: &str = "gitlab.com";

/// Which questions a forge understands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    GitHub,
    GitLab,
    /// Forgejo as well.
    Gitea,
}

/// Whether a server gave an answer with the value that only one kind of forge has.
fn has(reply: Result<Reply, AskError>, pointer: &str) -> Result<bool, AskError> {
    match reply {
        Ok(reply) if reply.status == 200 => {
            let answer = reply.read::<Value>().ok();
            Ok(answer.is_some_and(|answer| answer.pointer(pointer).is_some()))
        }
        // A forge of another kind may do anything with a page that it does not have.
        Ok(_) | Err(AskError::SentElsewhere) => Ok(false),
        Err(error) => Err(error),
    }
}

impl Kind {
    /// What is known without a question.
    pub(crate) fn known(place: &Place) -> Option<Self> {
        match place.host() {
            GITHUB => Some(Self::GitHub),
            GITLAB => Some(Self::GitLab),
            _ => None,
        }
    }

    /// Ask a server for what only one kind of forge has, and do not name the repository yet.
    pub(crate) fn find(place: &Place, client: &Client<'_>) -> Result<Self, AskError> {
        let origin = place.origin();
        if has(client.get(&origin, "/api/v1/version"), "/version")? {
            return Ok(Self::Gitea);
        }
        // The value is `null` for somebody who is not signed in. Another server with the same
        // interface does not know the word.
        let query = r#"{"query":"{ metadata { version } }"}"#;
        if has(client.post(&origin, GRAPHQL, query), "/data/metadata")? {
            return Ok(Self::GitLab);
        }
        if has(client.get(&origin, "/api/v3/meta"), "/installed_version")? {
            return Ok(Self::GitHub);
        }
        Err(AskError::UnknownKind)
    }
}
