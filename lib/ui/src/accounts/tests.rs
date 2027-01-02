use super::{
    explain, remark,
    search::{Finding, Proof},
};
use crate::{env::WindowCommand, testing::Stage};
use egui::{Key, Modifiers, lerp, pos2, vec2};
use gitgrs_fixture::{Fixture, WebAnswer, WebRequest, WebServer};
use gitgrs_git::{RemoteName, Repository};
use pretty_assertions::assert_eq;

/// A Gitea where the author of each commit that it has is `ada`, and the committer is `web-flow`.
fn forge(commits: Vec<String>) -> WebServer {
    let people = r#"{"author":{"login":"ada"},"committer":{"login":"web-flow"}}"#;
    WebServer::start(move |request| {
        let line = request.line.as_str();
        let has = |commit: &String| line.contains(&format!("/git/commits/{commit}?"));
        if line == "GET /api/v1/version" {
            WebAnswer::new(200, r#"{"version":"1.22.0"}"#)
        } else if commits.iter().any(has) {
            WebAnswer::new(200, people)
        } else if line.contains("/git/commits/") || line.contains("/private") {
            WebAnswer::new(404, "{}")
        } else {
            WebAnswer::new(200, "{}")
        }
    })
}

fn add_remote(fixture: &Fixture, name: &str, server: &WebServer, path: &str) {
    let url = format!("http://{}/{path}", server.address());
    fixture.git(["remote", "add", name, &url]);
}

/// The commits that the server was asked about.
fn asked(server: &WebServer) -> Vec<String> {
    let commit = |request: WebRequest| {
        let (_, rest) = request.line.split_once("/git/commits/")?;
        Some(rest.split_once('?')?.0.to_owned())
    };
    server.requests().into_iter().filter_map(commit).collect()
}

/// A commit by Ada that Bob has committed.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    commit_as_ada(&fixture, "First");
    fixture
}

fn commit_as_ada(fixture: &Fixture, message: &str) -> String {
    fixture.git(["config", "author.name", "Ada"]);
    fixture.git(["config", "author.email", "ada@example.com"]);
    fixture.git(["config", "committer.name", "Bob"]);
    fixture.git(["config", "committer.email", "bob@example.com"]);
    fixture.commit(message);
    fixture.git(["rev-parse", "HEAD"])
}

fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("ada@example.com");
    stage
}

#[test]
fn a_name_is_plain_text_without_remotes() {
    let mut stage = opened(&fixture());
    stage.click("Ada");
    stage.frame();
    assert!(!stage.shows("Accounts of"));
}

#[test]
fn a_click_on_a_name_lists_the_accounts_of_each_remote() {
    let fixture = fixture();
    let server = forge(vec![fixture.git(["rev-parse", "HEAD"])]);
    add_remote(&fixture, "origin", &server, "ada/work.git");
    add_remote(&fixture, "again", &server, "ada/work");
    add_remote(&fixture, "fork", &server, "bob/work");
    add_remote(&fixture, "secret", &server, "ada/private");
    fixture.git(["remote", "add", "local", "/srv/work"]);
    let mut stage = opened(&fixture);
    stage.finish_jobs();
    assert_eq!(server.requests(), [], "nobody has clicked yet");
    stage.click("Ada");
    stage.wait_for("Accounts of Ada");
    stage.wait_until("the answers", |stage| !stage.shows("Asking"));
    let host = server.address();
    // One line for the same account, although two repositories were asked about.
    assert!(stage.shows(&format!("{host} (again, origin, fork, secret)")));
    assert!(stage.shows("local") && stage.shows("It is on this computer"));
    assert!(!stage.shows("Found by commit"), "it is the one on screen");
    let profile = format!("http://{host}/ada");
    stage.click("Copy link");
    stage.wait_until("the link", |stage| stage.copied.as_ref() == Some(&profile));
    stage.click("Open profile");
    stage.frame();
    assert!(stage.commands.contains(&WindowCommand::OpenUri(profile)));
    let questions = server.requests().len();
    stage.key(Modifiers::NONE, Key::Escape);
    stage.wait_until("the end", |stage| !stage.shows("Accounts of"));
    stage.click("Ada");
    stage.wait_for("Open profile");
    assert_eq!(server.requests().len(), questions, "it was known");
}

#[test]
fn the_committer_has_an_account_too() {
    let fixture = fixture();
    let server = forge(vec![fixture.git(["rev-parse", "HEAD"])]);
    add_remote(&fixture, "origin", &server, "ada/work");
    let mut stage = opened(&fixture);
    stage.click("Bob");
    stage.wait_for("Accounts of Bob");
    stage.wait_for("web-flow");
    assert!(stage.shows("With the email address bob@example.com"));
}

/// The remote does not have the last commit.
#[test]
fn an_older_commit_stands_in_for_one_that_was_not_pushed() {
    let fixture = fixture();
    let pushed = fixture.git(["rev-parse", "HEAD"]);
    let server = forge(vec![pushed.clone()]);
    add_remote(&fixture, "origin", &server, "ada/work");
    fixture.git(["update-ref", "refs/remotes/origin/main", &pushed]);
    let last = commit_as_ada(&fixture, "Second");
    let mut stage = opened(&fixture);
    stage.click("Ada");
    stage.wait_for("Open profile");
    let remark = format!("Found by commit {}", pushed.get(..7).unwrap_or_default());
    assert!(stage.shows(&remark));
    assert_eq!(asked(&server), [last, pushed]);
}

#[test]
fn without_a_commit_on_the_remote_the_dialog_says_so() {
    let fixture = fixture();
    let server = forge(Vec::new());
    add_remote(&fixture, "origin", &server, "ada/work");
    add_remote(&fixture, "secret", &server, "ada/private");
    let mut stage = opened(&fixture);
    stage.click("Ada");
    stage.wait_for("No commit with this email address was found on origin, so gitgrs cannot ask");
    stage.wait_for("The server has no such repository");
    assert!(!stage.shows("Open profile"));
}

#[test]
fn a_name_that_is_read_from_the_right_can_be_clicked() {
    let fixture = fixture();
    fixture.git(["config", "author.name", "עדה"]);
    fixture.git(["commit", "--quiet", "--allow-empty", "--message=Second"]);
    let server = forge(vec![fixture.git(["rev-parse", "HEAD"])]);
    add_remote(&fixture, "origin", &server, "ada/work");
    let mut stage = opened(&fixture);
    let address = stage.find("ada@example.com");
    stage.click_at(address.left_center() - vec2(20.0, 0.0));
    stage.wait_for("Accounts of");
    stage.wait_for("Open profile");
}

/// The server tells nothing about a co-author, so that it is asked about a commit of theirs.
#[test]
fn the_name_in_a_trailer_is_a_link_too() {
    let fixture = fixture();
    fixture.git(["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let pushed = fixture.git(["rev-parse", "HEAD"]);
    fixture.git(["config", "author.email", "eve@example.com"]);
    let trailer = "Co-Authored-By: Ada Lovelace <ada@example.com>";
    let message = format!("Second\n\nWith Ada Lovelace <ada@example.com>\n\n{trailer}");
    fixture.commit(&message);
    let server = forge(vec![pushed.clone()]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for(trailer);
    let name = |stage: &Stage, line: &str| {
        let rect = stage.find(line);
        let letters = line.find("Lovelace").expect("the name") as f32 + 2.5;
        pos2(
            lerp(rect.x_range(), letters / line.len() as f32),
            rect.center().y,
        )
    };
    stage.click_at(name(&stage, trailer));
    stage.frame();
    assert!(!stage.shows("Accounts of"), "there is no remote");
    add_remote(&fixture, "origin", &server, "ada/work");
    stage.key(Modifiers::NONE, Key::F5);
    stage.finish_jobs();
    stage.click_at(name(&stage, "With Ada Lovelace <ada@example.com>"));
    stage.frame();
    assert!(!stage.shows("Accounts of"), "it is no trailer");
    stage.click_at(name(&stage, trailer));
    stage.wait_for("Accounts of Ada Lovelace");
    stage.wait_for("Open profile");
    assert_eq!(asked(&server), [pushed]);
}

/// GitLab does not tell who the committer is.
#[test]
fn a_server_that_knows_only_authors_is_asked_about_another_commit() {
    let fixture = Fixture::new();
    for name in ["author", "committer"] {
        fixture.git(["config", &format!("{name}.name"), "Bob"]);
        fixture.git(["config", &format!("{name}.email"), "bob@example.com"]);
    }
    fixture.commit("By Bob");
    let authored = fixture.git(["rev-parse", "HEAD"]);
    let committed = commit_as_ada(&fixture, "Committed by Bob");
    commit_as_ada(&fixture, "Another");
    fixture.git(["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let server = WebServer::start(move |request| {
        if request.line != "POST /api/graphql" {
            return WebAnswer::new(404, "");
        }
        if request.body.contains("metadata") {
            return WebAnswer::new(200, r#"{"data":{"metadata":null}}"#);
        }
        assert!(!request.body.contains(&committed), "it was not the author");
        let commit = if request.body.contains(&authored) {
            r#"{"author":{"username":"bob"}}"#
        } else {
            "null"
        };
        let project = format!(r#"{{"repository":{{"commit":{commit}}}}}"#);
        WebAnswer::new(200, format!(r#"{{"data":{{"project":{project}}}}}"#))
    });
    add_remote(&fixture, "origin", &server, "group/below/work");
    let mut stage = opened(&fixture);
    stage.click("Bob");
    stage.wait_for("Found by commit");
    assert!(stage.shows("bob"));
}

/// These ways are only for servers on the internet, which no test asks.
#[test]
fn the_dialog_says_how_an_account_was_found() {
    let fixture = fixture();
    commit_as_ada(&fixture, "Second");
    fixture.git(["remote", "add", "origin", "https://github.com/ada/work"]);
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let commit = |name: &str| repository.resolve(name.into()).expect("a commit");
    let [shown, other] = ["HEAD", "HEAD~1"].map(commit);
    let found_by = format!("Found by commit {}", other.abbreviated());
    for (proof, expected) in [
        (Proof::Commit(shown), None),
        (Proof::Commit(other), Some(found_by.as_str())),
        (Proof::Address, Some("Named by the email address")),
        (
            Proof::PublicCommit,
            Some("Found by a public commit on GitHub"),
        ),
    ] {
        assert_eq!(remark(proof, shown).as_deref(), expected);
    }
    let remotes: Vec<RemoteName> = repository.refs().expect("read the refs").remotes;
    let reason = explain(&Finding::NoCommit { is_searched: true }, &remotes);
    let expected =
        "No commit with this email address was found on origin, nor by the search of GitHub.";
    assert_eq!(reason, expected);
}
