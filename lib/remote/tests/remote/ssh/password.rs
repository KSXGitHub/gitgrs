use super::{PASSWORD, Scene};
use crate::support::{Script, SshOptions};
use gitgrs_remote::RemoteError;
use pretty_assertions::assert_eq;

#[test]
fn a_password_is_asked_until_it_is_right_and_then_remembered() {
    // The user name of an answer makes no difference.
    let script = Script::default().with_logins([("other", "wrong"), ("git", "right")]);
    let scene = Scene::new(PASSWORD, script);
    scene.fetch().expect("fetch");
    scene.assert_fetched();
    scene.fetch().expect("fetch again");
    assert_eq!(
        scene.script.questions(),
        ["password of git", "password of git again"],
    );
    assert_eq!(
        scene.server.events(),
        [
            "password of git: false",
            "password of git: true",
            &scene.upload_pack(),
            "password of git: true",
            &scene.upload_pack(),
        ],
    );
}

impl Scene {
    /// Let the next fetch make two connections: the server has a tag of a commit
    /// that the other repository has as well.
    fn add_tag_of_known_commit(&self) {
        let path = self.source.path().to_str().expect("a temporary path");
        self.follower.git(["fetch", "--quiet", path, "main"]);
        self.source
            .git(["tag", "--annotate", "--message=one", "one", "main"]);
    }

    /// Whether each of the passwords that the server got was right.
    fn logins(&self) -> Vec<bool> {
        let events = self.server.events();
        let logins = events
            .iter()
            .filter_map(|event| event.strip_prefix("password of git: "));
        logins.map(|is_right| is_right == "true").collect()
    }
}

#[test]
fn a_password_that_is_not_to_be_remembered_is_for_one_fetch() {
    let script = Script::default().with_logins([("git", "right"); 2]);
    let scene = Scene::new(PASSWORD, script.for_one_operation());
    scene.add_tag_of_known_commit();
    scene.fetch().expect("fetch");
    assert_eq!(scene.script.questions(), ["password of git"]);
    assert_eq!(scene.logins(), [true; 2]);
    scene.fetch().expect("fetch again");
    assert_eq!(scene.script.questions(), ["password of git"; 2]);
}

#[test]
fn a_password_that_changes_during_a_fetch_is_asked_for_again() {
    let options = SshOptions {
        next_password: Some("new"),
        ..PASSWORD
    };
    let script = Script::default().with_logins([("git", "right"), ("git", "new")]);
    let scene = Scene::new(options, script.for_one_operation());
    scene.add_tag_of_known_commit();
    scene.fetch().expect("fetch");
    assert_eq!(
        scene.script.questions(),
        ["password of git", "password of git again"],
    );
    assert_eq!(scene.logins(), [true, false, true]);
}

#[test]
fn a_remembered_password_that_has_changed_is_asked_for_again() {
    let script = Script::default().with_logins([("git", "right"), ("git", "new")]);
    let scene = Scene::new(PASSWORD, script);
    scene.fetch().expect("fetch");
    scene.server.change_password("new");
    scene.fetch().expect("fetch with the new password");
    scene.fetch().expect("fetch again");
    assert_eq!(
        scene.script.questions(),
        ["password of git", "password of git again"],
    );
}

#[test]
fn a_user_who_gives_up_is_told_whether_the_server_refused_something() {
    let scene = Scene::new(PASSWORD, Script::default());
    let error = scene.fetch().expect_err("no password");
    assert!(
        matches!(error, RemoteError::AuthenticationCancelled { .. }),
        "{error:?}",
    );
    let scene = Scene::new(PASSWORD, Script::default().with_logins([("git", "wrong")]));
    let error = scene.fetch().expect_err("a wrong password");
    assert!(
        matches!(error, RemoteError::AuthenticationFailed { .. }),
        "{error:?}",
    );
}
