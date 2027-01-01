use super::{PASSWORD, Scene};
use crate::support::{Runs, Script, SshOptions};
use gitgrs_remote::RemoteError;
use pretty_assertions::assert_eq;

/// What a fetch fails with where the server does `runs` for every command.
fn error_where(runs: Runs) -> String {
    let options = SshOptions { runs, ..PASSWORD };
    let scene = Scene::new(options, Script::default().with_logins([("git", "right")]));
    let error = scene.fetch().expect_err("the server fails").to_string();
    let server = format!("127.0.0.1:{}", scene.server.port());
    error.replace(&server, "SERVER")
}

#[test]
fn a_missing_repository_is_reported_as_such() {
    let scene = Scene::new(PASSWORD, Script::default().with_logins([("git", "right")]));
    let url = scene.server.url("nowhere.git");
    scene.follower.git(["remote", "set-url", "origin", &url]);
    let error = scene.fetch().expect_err("there is no repository");
    assert!(
        matches!(&error, RemoteError::RepositoryNotFound { url: found } if *found == url),
        "{error:?}",
    );
}

#[test]
fn what_a_program_complains_about_is_shown() {
    assert_eq!(
        error_where(Runs::Only("echo pay first >&2; exit 1")),
        "the server reported: pay first",
    );
}

#[test]
fn a_program_that_fails_without_a_word_is_an_error() {
    assert_eq!(
        error_where(Runs::Only("exit 1")),
        "the server reported: the program has failed without a message",
    );
}

#[test]
fn a_server_that_runs_no_programs_is_an_error() {
    assert_eq!(
        error_where(Runs::Nothing),
        "SSH: SERVER does not run git commands",
    );
}
