//! Addresses that have the port of the server in brackets.

use super::{PASSWORD, Scene};
use crate::support::{Script, open, origin, push, ref_name};
use gitgrs_remote::{
    CloneOptions, PushOptions, PushSource, PushSpec, PushStatus, RemoteError, RemoteUrl, clone,
};
use pretty_assertions::assert_eq;

fn scene() -> (Scene, String) {
    let scene = Scene::new(
        PASSWORD,
        Script::default().with_logins([("git", "right"); 3]),
    );
    let path = scene.source.path().display().to_string();
    let port = scene.server.port();
    (scene, format!("[git@127.0.0.1:{port}]:{path}/.git"))
}

#[test]
fn a_remote_that_git_made_with_brackets_can_be_fetched_from_and_pushed_to() {
    let (scene, address) = scene();
    let follower = &scene.follower;
    follower.git(["remote", "set-url", "origin", &address]);
    scene.fetch().expect("fetch");
    scene.assert_fetched();
    let spec = PushSpec {
        source: Some(PushSource::Ref(ref_name("refs/remotes/origin/main"))),
        destination: ref_name("refs/heads/copy"),
        force: false,
        expected: None,
    };
    let options = PushOptions::default();
    let report = push(
        &open(follower),
        &origin(),
        &[spec],
        &options,
        &scene.session,
    );
    let report = report.expect("push");
    assert_eq!(report.refs[0].status, PushStatus::Updated);
    let stays = follower.git(["config", "remote.origin.url"]);
    assert_eq!(stays, address, "the configuration is what it was");
}

#[test]
fn a_clone_from_an_address_with_brackets_is_a_usual_one() {
    let (scene, address) = scene();
    let url = RemoteUrl::parse(&address).expect("a URL");
    let target = scene.home.path().join("clone");
    clone(&url, &target, CloneOptions::default(), &scene.session).expect("clone");
    let config = scene.home.git_in(&target, ["config", "remote.origin.url"]);
    assert!(config.starts_with("ssh://git@127.0.0.1:"), "{config}");
}

#[test]
fn a_remote_whose_path_starts_nowhere_is_refused_with_advice() {
    let (scene, _) = scene();
    let address = "[git@127.0.0.1:22]:a.git";
    scene.follower.git(["remote", "set-url", "origin", address]);
    let error = scene.fetch().expect_err("ambiguous");
    assert!(
        matches!(error, RemoteError::RelativeAddress { .. }),
        "{error:?}",
    );
}
