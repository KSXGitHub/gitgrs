use super::{Finding, Proof, Search, SearchError, Subject};
use crate::accounts::Person;
use gitgrs_fixture::{Fixture, WebAnswer, WebServer};
use gitgrs_forge::{AskError, Forges, Place};
use gitgrs_git::{Repository, Role};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::sync::Arc;

/// A repository with one commit by Eve, which was fetched from `origin`.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.git(["remote", "add", "origin", "https://forge.example/ada/work"]);
    commit(&fixture);
    fixture.git(["update-ref", "refs/remotes/origin/main", "HEAD"]);
    fixture
}

fn commit(fixture: &Fixture) {
    fixture.git(["config", "user.email", "eve@example.com"]);
    fixture.commit("Work");
}

/// A search for an address that the last commit names. The server is in the place of github.com.
fn search(fixture: &Fixture, server: &WebServer, email: &str, role: Option<Role>) -> Search {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let snapshot = Arc::new(repository.refs().expect("read the refs"));
    let person = Person {
        name: "Ada".to_owned(),
        email: email.into(),
        commit: repository.resolve("HEAD".into()).expect("a commit"),
        role,
    };
    let subject = Subject {
        repository,
        snapshot,
        person,
    };
    let forges = Forges::with_github(&format!("http://{}", server.address()));
    Search::new(subject, forges)
}

fn place(host: &str) -> Place {
    let place = match host.split_once(':') {
        Some((name, port)) => Place::new(false, name, port.parse().ok(), "ada/work"),
        None => Place::new(true, host, None, "ada/work"),
    };
    place.expect("a place")
}

/// Ask the forge at a host who has an address that the last commit names.
fn ask(
    fixture: &Fixture,
    server: &WebServer,
    host: &str,
    email: &str,
    role: Option<Role>,
) -> Result<Finding, SearchError> {
    let search = search(fixture, server, email, role);
    let remotes = &search.subject.snapshot.remotes;
    search.ask(&place(host), remotes, &Cancel::default())
}

/// The profile of the account, and how it is known.
fn account(finding: Result<Finding, SearchError>) -> (String, Proof) {
    match finding {
        Ok(Finding::Account { account, proof }) => (account.profile().to_owned(), proof),
        other => panic!("{other:?}"),
    }
}

/// A GitHub that knows no commit of the repository, and finds one in another repository for
/// every address.
fn github(about_commit: u16) -> WebServer {
    WebServer::start(move |request| {
        let line = request.line.replace("%40", "@");
        let Some((_, rest)) = line.split_once("GET /search/commits?q=author-email:") else {
            return WebAnswer::new(about_commit, r#"{"author":null,"committer":null}"#);
        };
        let email = rest.strip_suffix("&per_page=1").expect("one commit");
        let commit = format!(r#"{{"author":{{"email":"{email}"}}}}"#);
        let item = format!(r#"{{"author":{{"login":"ada"}},"commit":{commit}}}"#);
        WebAnswer::new(200, format!(r#"{{"items":[{item}]}}"#))
    })
}

/// How many requests had some text in them, wherever it was.
fn mentions(server: &WebServer, text: &str) -> usize {
    let requests = server.requests().into_iter();
    let texts = requests.map(|request| format!("{request:?}").replace("%40", "@"));
    texts.filter(|request| request.contains(text)).count()
}

#[test]
fn github_looks_for_a_public_commit_once() {
    let fixture = fixture();
    let server = github(200);
    let expected = ("https://github.com/ada".to_owned(), Proof::PublicCommit);
    for _ in 0..2 {
        let found = ask(&fixture, &server, "github.com", "noreply@once.dev", None);
        assert_eq!(account(found), expected);
    }
    assert_eq!(mentions(&server, "noreply@once.dev"), 1);
    // The author of the commit has no account, and yet another commit of theirs may say more.
    let author = Some(Role::Author);
    let found = ask(&fixture, &server, "github.com", "eve@example.com", author);
    assert_eq!(account(found), expected);
}

/// GitHub does not have the address yet, so that it must not learn of it.
#[test]
fn an_address_that_was_not_fetched_is_not_sent() {
    let fixture = fixture();
    commit(&fixture);
    let server = github(422);
    for role in [None, Some(Role::Author)] {
        let found = ask(&fixture, &server, "github.com", "ada@unfetched.dev", role);
        let found = found.expect("an answer");
        assert_eq!(found, Finding::NoCommit { is_searched: false });
    }
    assert_eq!(mentions(&server, "unfetched"), 0);
    assert_eq!(mentions(&server, "author-email"), 0);
}

#[test]
fn an_address_is_sent_to_no_other_server() {
    let fixture = fixture();
    for kind in ["/api/v3/meta", "/api/v1/version"] {
        let server = WebServer::start(move |request| {
            if request.line == format!("GET {kind}") {
                WebAnswer::new(200, r#"{"installed_version":"3","version":"1"}"#)
            } else {
                WebAnswer::new(404, "{}")
            }
        });
        let host = server.address();
        // The last one has an account of its own on another forge.
        let hidden = "1+ada@users.noreply.github.com";
        for email in ["ada@elsewhere.dev", "eve@example.com", hidden] {
            for role in [None, Some(Role::Author)] {
                let found = ask(&fixture, &server, host, email, role);
                assert!(!matches!(found, Ok(Finding::Account { .. })), "{found:?}");
                assert_eq!(mentions(&server, email), 0);
            }
        }
        assert!(mentions(&server, "ada/work") > 0, "{kind}");
        assert_eq!(mentions(&server, "author-email"), 0);
    }
}

/// The server could be another one than the commits were fetched from.
#[test]
fn an_address_is_not_sent_if_the_server_does_not_have_what_was_fetched() {
    let fixture = fixture();
    let server = github(422);
    let found = ask(&fixture, &server, "github.com", "eve@example.com", None);
    let found = found.expect("an answer");
    assert!(matches!(found, Finding::UnknownCommit(_)), "{found:?}");
    assert_eq!(mentions(&server, "author-email"), 0);
}

#[test]
fn an_address_that_names_its_account_needs_no_answer() {
    let fixture = fixture();
    commit(&fixture);
    // It is a private repository, or the limit is reached.
    let servers = [404, 403, 429].map(github);
    let email = "1815+Ada-L@users.noreply.github.com";
    let author = Some(Role::Author);
    let expected = ("https://github.com/Ada-L".to_owned(), Proof::Address);
    for server in servers {
        let found = ask(&fixture, &server, "github.com", email, author);
        assert_eq!(account(found), expected);
        assert_eq!(mentions(&server, "author-email"), 0);
    }
}

/// The reason is the one that the questions about commits have given.
#[test]
fn a_search_that_is_refused_changes_nothing() {
    let fixture = fixture();
    for status in [401, 403, 422] {
        let server = WebServer::start(move |_| WebAnswer::new(status, "{}"));
        let found = ask(&fixture, &server, "github.com", "ada@refused.dev", None);
        let found = found.expect("an answer");
        assert_eq!(found, Finding::NoCommit { is_searched: false });
        assert_eq!(mentions(&server, "ada@refused.dev"), 1);
    }
    let server = WebServer::start(|_| WebAnswer::new(429, ""));
    let found = ask(&fixture, &server, "github.com", "ada@refused.dev", None);
    let error = found.expect_err("the limit is reached");
    assert!(matches!(error, SearchError::Ask(AskError::Limited { .. })));
}

#[test]
fn nothing_is_found_for_an_address_that_nobody_has_committed_with() {
    let fixture = fixture();
    let server = WebServer::start(|_| WebAnswer::new(200, r#"{"items":[]}"#));
    let found = ask(&fixture, &server, "github.com", "ada@unused.dev", None);
    let found = found.expect("an answer");
    assert_eq!(found, Finding::NoCommit { is_searched: true });
}
