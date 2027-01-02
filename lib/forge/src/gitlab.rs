use crate::{Answer, AskError, Question, Role, client::Client};
use serde::Deserialize;
use serde_json::json;

/// The interface that answers a question as a whole.
pub(crate) const GRAPHQL: &str = "/api/graphql";

const QUERY: &str = "query($path: ID!, $commit: String!) { \
    project(fullPath: $path) { repository { commit(ref: $commit) { author { username } } } } }";

/// What comes with a value, which is `null` if the query failed.
#[derive(Deserialize)]
struct Envelope {
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    project: Option<Project>,
}

#[derive(Deserialize)]
struct Project {
    repository: Option<Repository>,
}

#[derive(Deserialize)]
struct Repository {
    commit: Option<Commit>,
}

#[derive(Deserialize)]
struct Commit {
    author: Option<User>,
}

#[derive(Deserialize)]
struct User {
    username: String,
}

pub(crate) fn ask(question: Question<'_>, client: &Client<'_>) -> Result<Answer, AskError> {
    let place = question.place;
    if question.role == Role::Committer {
        return Ok(Answer::AuthorsOnly);
    }
    let variables = json!({ "path": place.full_path(), "commit": question.commit });
    let body = json!({ "query": QUERY, "variables": variables });
    let reply = client.post(&place.origin(), GRAPHQL, &body.to_string())?;
    if reply.status != 200 {
        return Err(reply.refusal());
    }
    let envelope: Envelope = reply.read()?;
    let data = envelope.data.ok_or(AskError::Unintelligible)?;
    let Some(project) = data.project else {
        return Ok(Answer::NoRepository);
    };
    let commit = project.repository.and_then(|repository| repository.commit);
    Ok(match commit {
        Some(commit) => Answer::of(place, commit.author.map(|author| author.username)),
        None => Answer::NoCommit,
    })
}
