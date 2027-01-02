//! Questions to servers on this machine that answer like the forges do.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may panic"
)]

use gitgrs_fixture::{WebAnswer, WebRequest, WebServer};
use gitgrs_forge::{Answer, AskError, Forges, Place, Question, Role};
use pretty_assertions::assert_eq;
use std::{
    cell::Cell,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const PEOPLE: &str = r#"{"author":{"login":"ada","html_url":"https://evil.example"},"committer":{"login":"web-flow"}}"#;
const GITEA_COMMIT: &str = "GET /api/v1/repos/a/b/git/commits/0123456789abcdef0123456789abcdef01234567?stat=false&verification=false&files=false";
const GITHUB_COMMIT: &str =
    "GET /api/v3/repos/a/b/commits/0123456789abcdef0123456789abcdef01234567?per_page=1";

fn place(server: &WebServer, path: &str) -> Place {
    let (host, port) = server.address().split_once(':').expect("a port");
    let port = port.parse().expect("a number");
    Place::new(false, host, Some(port), path).expect("a repository")
}

fn ask(server: &WebServer, role: Role) -> Result<Answer, AskError> {
    let question = Question {
        place: &place(server, "a/b"),
        commit: COMMIT,
        role,
    };
    Forges::default().ask(question, || false)
}

/// The login of the account, after a check of where its page is.
fn login(server: &WebServer, role: Role) -> String {
    match ask(server, role) {
        Ok(Answer::Account(account)) => {
            let login = account.login.to_string();
            let expected = format!("http://{}/{login}", server.address());
            assert_eq!(account.profile(), expected);
            assert_eq!(account.host, server.address());
            login
        }
        other => panic!("{other:?}"),
    }
}

fn missing() -> WebAnswer {
    WebAnswer::new(404, "<html>")
}

/// A Gitea that answers the question about the commit in this way.
fn gitea(about_commit: WebAnswer, about_repository: u16) -> WebServer {
    WebServer::start(move |request| match request.line.as_str() {
        "GET /api/v1/version" => WebAnswer::new(200, r#"{"version":"1.22.0"}"#),
        GITEA_COMMIT => about_commit.clone(),
        "GET /api/v1/repos/a/b" => WebAnswer::new(about_repository, "{}"),
        _ => missing(),
    })
}

fn github(about_commit: WebAnswer) -> WebServer {
    WebServer::start(move |request| match request.line.as_str() {
        "GET /api/v3/meta" => WebAnswer::new(200, r#"{"installed_version":"3.14.0"}"#),
        GITHUB_COMMIT => about_commit.clone(),
        _ => missing(),
    })
}

fn gitlab(project: &'static str) -> WebServer {
    WebServer::start(move |request| match request.line.as_str() {
        "POST /api/graphql" if request.body.contains("metadata") => {
            WebAnswer::new(200, r#"{"data":{"metadata":null}}"#)
        }
        "POST /api/graphql" => {
            WebAnswer::new(200, format!(r#"{{"data":{{"project":{project}}}}}"#))
        }
        // A page for people, where somebody has to sign in.
        _ => WebAnswer::new(302, "").with_header("Location: https://login.example/"),
    })
}

#[test]
fn each_forge_tells_the_accounts_of_a_commit() {
    for server in [
        gitea(WebAnswer::new(200, PEOPLE), 200),
        github(WebAnswer::new(200, PEOPLE)),
    ] {
        assert_eq!(login(&server, Role::Author), "ada");
        assert_eq!(login(&server, Role::Committer), "web-flow");
    }
    let server = gitlab(r#"{"repository":{"commit":{"author":{"username":"ada"}}}}"#);
    assert_eq!(login(&server, Role::Author), "ada");
    let committer = ask(&server, Role::Committer).expect("an answer");
    assert_eq!(committer, Answer::AuthorsOnly);
}

#[test]
fn a_question_names_the_commit_and_nobody() {
    let server = gitlab(r#"{"repository":{"commit":{"author":null}}}"#);
    let answer = ask(&server, Role::Author).expect("an answer");
    assert_eq!(answer, Answer::Nobody);
    let requests = server.requests();
    let WebRequest { body, .. } = requests.last().expect("a question");
    assert!(body.contains(COMMIT) && body.contains("a/b"), "{body}");
    for request in requests {
        let headers = request.headers.iter();
        let mut names = headers.filter_map(|header| Some(header.split_once(':')?.0));
        assert!(
            !names.any(|name| matches!(name, "authorization" | "cookie" | "private-token")),
            "{request:?}",
        );
    }
}

#[test]
fn a_forge_says_what_it_does_not_have() {
    let nobody = r#"{"author":null,"committer":{"login":""}}"#;
    for (server, expected) in [
        (gitea(WebAnswer::new(200, nobody), 200), Answer::Nobody),
        (gitea(missing(), 200), Answer::NoCommit),
        (gitea(missing(), 404), Answer::NoRepository),
        (github(WebAnswer::new(200, nobody)), Answer::Nobody),
        (github(WebAnswer::new(422, "{}")), Answer::NoCommit),
        (github(missing()), Answer::NoRepository),
        (gitlab("null"), Answer::NoRepository),
        (
            gitlab(r#"{"repository":{"commit":null}}"#),
            Answer::NoCommit,
        ),
    ] {
        let answer = ask(&server, Role::Author).expect("an answer");
        assert_eq!(answer, expected, "{:?}", server.requests());
    }
    let server = gitea(WebAnswer::new(200, nobody), 200);
    let committer = ask(&server, Role::Committer).expect("an answer");
    assert_eq!(committer, Answer::Nobody);
}

/// It could be a part of a URL that leads anywhere.
#[test]
fn a_login_that_is_no_word_is_not_shown() {
    let odd = r#"{"author":{"login":"../evil?x"},"committer":null}"#;
    let server = gitea(WebAnswer::new(200, odd), 200);
    let answer = ask(&server, Role::Author).expect("an answer");
    assert_eq!(answer, Answer::Nobody);
}

/// The kind is asked for once, and a server of no known kind is not told which repository it is.
#[test]
fn a_server_is_asked_what_it_is() {
    let server = gitea(WebAnswer::new(200, PEOPLE), 200);
    let forges = Forges::default();
    for _ in 0..2 {
        let question = Question {
            place: &place(&server, "a/b.git"),
            commit: COMMIT,
            role: Role::Author,
        };
        forges.ask(question, || false).expect("an answer");
    }
    let lines: Vec<_> = server
        .requests()
        .into_iter()
        .map(|request| request.line)
        .collect();
    assert_eq!(lines, ["GET /api/v1/version", GITEA_COMMIT, GITEA_COMMIT]);
    let other = WebServer::start(|_| WebAnswer::new(200, r#"{"data":{}}"#));
    let refused = ask(&other, Role::Author);
    assert!(matches!(refused, Err(AskError::UnknownKind)), "{refused:?}");
    for request in other.requests() {
        assert!(!request.line.contains("a/b") && !request.body.contains(COMMIT));
    }
}

#[test]
fn a_redirect_is_followed_on_the_same_server_alone() {
    let moved = |location: &'static str| {
        WebServer::start(move |request| match request.line.as_str() {
            "GET /api/v3/meta" => WebAnswer::new(200, r#"{"installed_version":"3"}"#),
            "GET /api/v3/repositories/1" => WebAnswer::new(200, PEOPLE),
            GITHUB_COMMIT => WebAnswer::new(301, "").with_header(format!("Location: {location}")),
            _ => missing(),
        })
    };
    assert_eq!(login(&moved("/api/v3/repositories/1"), Role::Author), "ada");
    let elsewhere = WebServer::start(|_| WebAnswer::new(200, PEOPLE));
    let address: &'static str = Box::leak(format!("//{}/", elsewhere.address()).into());
    for location in [address, "https://evil.example/", "relative"] {
        let refused = ask(&moved(location), Role::Author);
        assert!(
            matches!(refused, Err(AskError::SentElsewhere)),
            "{location}",
        );
    }
    assert_eq!(elsewhere.requests(), []);
    let circle =
        moved("/api/v3/repos/a/b/commits/0123456789abcdef0123456789abcdef01234567?per_page=1");
    let refused = ask(&circle, Role::Author);
    assert!(matches!(refused, Err(AskError::SentElsewhere)));
}

#[test]
fn a_server_can_ask_for_patience() {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("a clock");
    let reset = now.as_secs() + 600;
    let used_up = WebAnswer::new(403, "{}").with_header("X-RateLimit-Remaining: 0");
    for (answer, expected) in [
        (
            WebAnswer::new(429, "").with_header("Retry-After: 90"),
            Some(90),
        ),
        (WebAnswer::new(429, ""), None),
        (
            used_up.with_header(format!("X-RateLimit-Reset: {reset}")),
            Some(600),
        ),
    ] {
        match ask(&github(answer), Role::Author) {
            Err(AskError::Limited { wait }) => {
                let wait = wait.as_ref().map(Duration::as_secs);
                // The clock goes on.
                let gone = expected.zip(wait).map(|(expected, wait)| expected - wait);
                assert!(expected.is_none() == wait.is_none(), "{wait:?}");
                assert!(gone.is_none_or(|gone| gone < 30), "{wait:?}");
            }
            other => panic!("{other:?}"),
        }
    }
    let private = ask(&github(WebAnswer::new(403, "{}")), Role::Author);
    assert!(matches!(private, Err(AskError::SignInRequired)));
}

#[test]
fn what_is_no_answer_is_an_error() {
    let large = format!(r#"{{"author":null,"x":"{}"}}"#, "x".repeat(1 << 20));
    let refused = ask(&github(WebAnswer::new(200, large)), Role::Author);
    assert!(
        matches!(refused, Err(AskError::Connection(_))),
        "{refused:?}",
    );
    let refused = ask(&github(WebAnswer::new(200, "<html>")), Role::Author);
    assert!(matches!(refused, Err(AskError::Unintelligible)));
    let refused = ask(&github(WebAnswer::new(500, "")), Role::Author);
    assert!(matches!(refused, Err(AskError::Status(500))));
}

#[test]
fn nothing_more_is_asked_once_it_is_cancelled() {
    let server = gitea(WebAnswer::new(200, PEOPLE), 200);
    let question = Question {
        place: &place(&server, "a/b"),
        commit: COMMIT,
        role: Role::Author,
    };
    let asked = Cell::new(0);
    let is_cancelled = || asked.replace(asked.get() + 1) == 1;
    let stopped = Forges::default().ask(question, is_cancelled);
    assert!(matches!(stopped, Err(AskError::Cancelled)));
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_server_that_is_not_there_is_an_error() {
    let place = Place::new(false, "127.0.0.1", Some(1), "a/b").expect("a repository");
    let question = Question {
        place: &place,
        commit: COMMIT,
        role: Role::Author,
    };
    let refused = Forges::default().ask(question, || false);
    assert!(matches!(refused, Err(AskError::Connection(_))));
}

/// Look for an address at a server in the place of github.com.
fn search(server: &WebServer, host: &str, email: &str) -> Result<Option<Answer>, AskError> {
    let forges = Forges::with_github(&format!("http://{}", server.address()));
    let place = Place::new(true, host, None, "a/b").expect("a repository");
    forges.search(&place, email, || false)
}

#[test]
fn a_search_is_about_one_address_alone() {
    let found = |email: &str, login: &str| {
        let items =
            format!(r#"[{{"author":{login},"commit":{{"author":{{"email":"{email}"}}}}}}]"#);
        WebServer::start(move |_| WebAnswer::new(200, format!(r#"{{"items":{items}}}"#)))
    };
    let email = "1+a&b=c#d@a.dev";
    let server = found("1+A&b=c#d@a.dev", r#"{"login":"ada"}"#);
    let answer = search(&server, "github.com", email).expect("an answer");
    let Some(Answer::Account(account)) = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(account.profile(), "https://github.com/ada");
    let line = "GET /search/commits?q=author-email:1%2Ba%26b%3Dc%23d%40a.dev&per_page=1";
    let requests = server.requests();
    let lines: Vec<_> = requests
        .iter()
        .map(|request| request.line.as_str())
        .collect();
    assert_eq!(lines, [line]);
    for (written, login) in [("eve@a.dev", r#"{"login":"eve"}"#), ("ada@a.dev", "null")] {
        let server = found(written, login);
        let answer = search(&server, "github.com", "ada@a.dev").expect("an answer");
        assert_eq!(answer, Some(Answer::Nobody), "{written}");
    }
}

/// It could have more to say to the search, or it is for another server.
#[test]
fn a_search_that_must_not_be_done_sends_nothing() {
    let server = WebServer::start(|_| WebAnswer::new(200, r#"{"items":[]}"#));
    for email in [
        "ada@a.dev user:eve",
        "ada@a.dev:eve",
        r#""ada"@a.dev"#,
        "ada@a.dev\n",
        "ada",
        "",
    ] {
        let answer = search(&server, "github.com", email).expect("no question");
        assert_eq!(answer, None, "{email}");
    }
    for host in ["github.example.com", "gitlab.com", "codeberg.org"] {
        let answer = search(&server, host, "ada@a.dev").expect("no question");
        assert_eq!(answer, None, "{host}");
    }
    assert_eq!(server.requests(), []);
}
