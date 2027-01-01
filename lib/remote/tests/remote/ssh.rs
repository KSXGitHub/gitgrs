mod command;
mod complaint;
mod host_key;

use crate::support::{
    Hooks, Runs, Script, SshOptions, SshServer, bare, environment, follower, new_key, noise, open,
    origin, push, ref_name, session_with, start_agent,
};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    CloneOptions, FetchOptions, PushOptions, PushSource, PushSpec, PushStatus, Rejection,
    RemoteError, RemoteResult, RemoteUrl, Session, clone, fetch,
};
use pretty_assertions::assert_eq;
use russh::keys::{Algorithm, EcdsaCurve, PrivateKey, key::safe_rng, ssh_key::LineEnding};
use std::{
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

const PASSWORD: SshOptions = SshOptions {
    password: Some("right"),
    question: None,
    keys: Vec::new(),
    needs_both: false,
    is_old: false,
    is_silent_at_the_end: false,
    host_keys: Vec::new(),
    runs: Runs::Everything,
};

/// A repository on a server, one that follows it, and the home directory of the
/// user.
struct Scene {
    source: Fixture,
    server: SshServer,
    follower: Fixture,
    home: Fixture,
    session: Session,
    script: Script,
}

impl Scene {
    /// A scene where the user trusts the server.
    fn new(options: SshOptions, script: Script) -> Self {
        let scene = Self::with_unknown_host(options, script);
        let line = scene.server.known_hosts_line(scene.server.host_key());
        scene.home.write(".ssh/known_hosts", &line);
        scene
    }

    fn with_unknown_host(options: SshOptions, script: Script) -> Self {
        let source = Fixture::new();
        source.commit_file("file", "1", "one");
        let server = SshServer::start(source.path(), options);
        let home = Fixture::empty_directory();
        let mut session = session_with(script.clone());
        session.environment = environment([("HOME", home.path().display().to_string())]);
        Self {
            follower: follower(&server.url(".git")),
            source,
            server,
            home,
            session,
            script,
        }
    }

    fn fetch(&self) -> RemoteResult<()> {
        let repository = open(&self.follower);
        fetch(
            &repository,
            &origin(),
            FetchOptions::default(),
            &self.session,
        )
        .map(|_| ())
    }

    fn assert_fetched(&self) {
        assert_eq!(
            self.follower.git(["rev-parse", "origin/main"]),
            self.source.git(["rev-parse", "main"]),
        );
        self.follower.git(["fsck", "--strict"]);
    }

    fn add_key(&self, name: &str, key: &PrivateKey) {
        let text = key.to_openssh(LineEnding::LF).expect("the text of a key");
        self.home.write(format!(".ssh/{name}"), &text);
    }

    /// The name of the command that a fetch runs on the server.
    fn upload_pack(&self) -> String {
        format!(
            "run git-upload-pack '{}/.git'",
            self.source.path().display(),
        )
    }
}

fn accepting(key: &PrivateKey) -> SshOptions {
    SshOptions {
        keys: vec![key.public_key().clone()],
        ..SshOptions::default()
    }
}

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

#[test]
fn a_key_in_the_usual_place_is_used_without_a_question() {
    let curve = EcdsaCurve::NistP256;
    let kinds = [
        ("id_ed25519", Algorithm::Ed25519, "ssh-ed25519"),
        (
            "id_ecdsa",
            Algorithm::Ecdsa { curve },
            "ecdsa-sha2-nistp256",
        ),
        ("id_rsa", Algorithm::Rsa { hash: None }, "rsa-sha2-512"),
    ];
    for (name, algorithm, signature) in kinds {
        let key = new_key(algorithm);
        let scene = Scene::new(accepting(&key), Script::default());
        // The server does not know this one.
        scene.add_key("id_ed25519", &new_key(Algorithm::Ed25519));
        scene.add_key(name, &key);
        scene.fetch().expect("fetch");
        scene.assert_fetched();
        assert_eq!(scene.script.questions(), [""; 0]);
        assert_eq!(
            scene.server.events(),
            [format!("{signature} key of git"), scene.upload_pack()],
        );
    }
}

fn encrypted(key: &PrivateKey) -> PrivateKey {
    key.encrypt(&mut safe_rng(), "open").expect("encrypt a key")
}

#[test]
fn a_passphrase_is_asked_until_it_is_right_and_then_remembered() {
    let key = new_key(Algorithm::Ed25519);
    let script = Script::default().with_passphrases(["wrong", "open"]);
    let scene = Scene::new(accepting(&key), script);
    scene.add_key("id_ed25519", &encrypted(&key));
    scene.fetch().expect("fetch");
    scene.assert_fetched();
    scene.fetch().expect("fetch again");
    assert_eq!(
        scene.script.questions(),
        ["passphrase of id_ed25519", "passphrase of id_ed25519 again",],
    );
}

#[test]
fn no_passphrase_is_asked_for_a_key_that_the_server_does_not_want() {
    let scene = Scene::new(accepting(&new_key(Algorithm::Ed25519)), Script::default());
    scene.add_key("id_ed25519", &encrypted(&new_key(Algorithm::Ed25519)));
    let error = scene.fetch().expect_err("no key is known");
    assert!(
        matches!(&error, RemoteError::NoAcceptedKey { host } if host == "127.0.0.1"),
        "{error:?}",
    );
    assert_eq!(scene.script.questions(), [""; 0]);
}

/// The agent signs, and the configuration can limit which of its keys are tried.
#[test]
fn a_key_of_the_agent_is_used_unless_the_configuration_excludes_it() {
    let key = new_key(Algorithm::Ed25519);
    let mut scene = Scene::new(accepting(&key), Script::default());
    let socket = scene.home.path().join("agent");
    start_agent(&socket, key.clone());
    scene.session.environment = environment([
        ("HOME", scene.home.path().display().to_string()),
        ("SSH_AUTH_SOCK", socket.display().to_string()),
    ]);
    scene.fetch().expect("fetch");
    scene.assert_fetched();
    scene.home.write(".ssh/config", "IdentitiesOnly yes\n");
    let error = scene.fetch().expect_err("the key is not configured");
    assert!(
        matches!(error, RemoteError::NoAcceptedKey { .. }),
        "{error:?}",
    );
    let public = key.public_key().to_openssh().expect("a public key");
    scene.home.write(".ssh/id_rsa.pub", &public);
    scene
        .fetch()
        .expect("the public half is in a configured file");
}

#[test]
fn a_server_that_asks_its_own_questions_gets_the_answers() {
    let options = SshOptions {
        question: Some(("Code: ", "42")),
        ..SshOptions::default()
    };
    let logins = [("", "first"), ("", "41"), ("", "first"), ("", "42")];
    let scene = Scene::new(options, Script::default().with_logins(logins));
    scene.fetch().expect("fetch");
    scene.assert_fetched();
    assert_eq!(
        scene.script.questions(),
        [
            "Two things:\nAnything? of git",
            "Two things:\nCode: of git",
            "Two things:\nAnything? of git again",
            "Two things:\nCode: of git again",
        ],
    );
}

#[test]
fn a_server_can_want_a_key_and_a_password() {
    let key = new_key(Algorithm::Ed25519);
    let options = SshOptions {
        needs_both: true,
        password: Some("right"),
        ..accepting(&key)
    };
    let scene = Scene::new(options, Script::default().with_logins([("git", "right")]));
    scene.add_key("id_ed25519", &key);
    scene.fetch().expect("fetch");
    assert_eq!(
        scene.server.events(),
        [
            "ssh-ed25519 key of git",
            "password of git: true",
            &scene.upload_pack(),
        ],
    );
}

#[test]
fn the_configuration_can_say_everything_about_a_server() {
    let key = new_key(Algorithm::Ed25519);
    let scene = Scene::new(accepting(&key), Script::default());
    scene.add_key("for work", &key);
    let config = format!(
        "Host work\n  HostName 127.0.0.1\n  Port {}\n  User someone\n  \
         IdentityFile \"~/.ssh/for work\"\n",
        scene.server.port(),
    );
    scene.home.write(".ssh/config", &config);
    scene
        .follower
        .git(["remote", "set-url", "origin", "work:.git"]);
    scene.fetch().expect("fetch");
    scene.assert_fetched();
    assert_eq!(
        scene.server.events(),
        ["ssh-ed25519 key of someone", "run git-upload-pack '.git'"],
    );
}

#[test]
fn a_connection_can_go_through_another_server() {
    let script = Script::default().with_logins([("jumper", "right"), ("git", "right")]);
    let scene = Scene::new(PASSWORD, script);
    let jump = SshServer::start(scene.home.path(), PASSWORD);
    let known = [
        scene.server.known_hosts_line(scene.server.host_key()),
        jump.known_hosts_line(jump.host_key()),
    ];
    scene.home.write(".ssh/known_hosts", known.concat());
    let config = format!(
        "Host 127.0.0.1\n  ProxyJump jumper@bastion:{}\nHost bastion\n  HostName 127.0.0.1\n",
        jump.port(),
    );
    scene.home.write(".ssh/config", &config);
    scene.fetch().expect("fetch");
    scene.assert_fetched();
    assert_eq!(
        jump.events(),
        ["password of jumper: true", "tunnel to 127.0.0.1"],
    );
    assert_eq!(
        scene.script.questions(),
        ["password of jumper", "password of git"],
    );
}

#[test]
fn a_server_that_leads_to_itself_is_an_error() {
    let scene = Scene::new(PASSWORD, Script::default());
    scene
        .home
        .write(".ssh/config", "ProxyJump git@127.0.0.1,git@127.0.0.1\n");
    let error = scene.fetch().expect_err("a loop");
    assert!(error.to_string().contains("ProxyJump"), "{error}");
}

#[test]
fn a_server_without_version_two_is_understood() {
    let options = SshOptions {
        is_old: true,
        ..PASSWORD
    };
    let scene = Scene::new(options, Script::default().with_logins([("git", "right")]));
    scene.source.git(["tag", "-a", "-m", "one", "v1"]);
    scene.fetch().expect("fetch");
    scene.assert_fetched();
    scene.source.commit_file("file", "2", "two");
    scene.fetch().expect("fetch what is new");
    scene.assert_fetched();
    scene.follower.git(["rev-parse", "v1^{tag}"]);
}

#[test]
fn a_path_reaches_the_server_as_it_is() {
    let scene = Scene::new(PASSWORD, Script::default().with_logins([("git", "right")]));
    let name = "it's a $HOME `repo`!.git";
    scene.source.git(["clone", "--quiet", "--bare", ".", name]);
    let url = format!("git@work:{name}");
    let config = format!("HostName 127.0.0.1\nPort {}\n", scene.server.port());
    scene.home.write(".ssh/config", &config);
    scene.follower.git(["remote", "set-url", "origin", &url]);
    scene.fetch().expect("fetch");
    scene.assert_fetched();
}

#[test]
fn a_path_that_git_would_take_for_an_option_is_refused() {
    let scene = Scene::new(PASSWORD, Script::default());
    scene
        .follower
        .git(["remote", "set-url", "origin", "git@127.0.0.1:--version"]);
    let error = scene.fetch().expect_err("not a path");
    assert!(matches!(error, RemoteError::InvalidUrl { .. }), "{error:?}");
}

/// More than fits into the window of a channel.
fn large_file() -> Vec<u8> {
    noise(5_000_000)
}

/// An empty repository behind SSH, and a session that can log in to it.
struct EmptyRemote {
    repository: Fixture,
    server: SshServer,
    session: Session,
    _home: Fixture,
}

impl EmptyRemote {
    fn new() -> Self {
        let repository = bare();
        let server = SshServer::start(repository.path(), PASSWORD);
        let home = Fixture::empty_directory();
        let known_host = server.known_hosts_line(server.host_key());
        home.write(".ssh/known_hosts", known_host);
        let script = Script::default().with_logins([("git", "right")]);
        let mut session = session_with(script);
        session.environment = environment([("HOME", home.path().display().to_string())]);
        Self {
            repository,
            server,
            session,
            _home: home,
        }
    }
}

#[test]
fn a_clone_gets_what_a_push_sent() {
    let remote = EmptyRemote::new();
    let hooks = remote.repository.path().join("hooks");
    let script = "echo checked $1; test $1 != refs/heads/no";
    Hooks::install(&hooks, "update", script);
    let local = Fixture::new();
    local.commit_file("large", large_file(), "large");
    local.git(["remote", "add", "origin", &remote.server.url("")]);
    let specs = ["refs/heads/main", "refs/heads/no"].map(|destination| PushSpec {
        source: Some(PushSource::Ref(ref_name("refs/heads/main"))),
        destination: ref_name(destination),
        force: false,
        expected: None,
    });
    let options = PushOptions::default();
    let report = push(&open(&local), &origin(), &specs, &options, &remote.session).expect("push");
    let statuses = report.refs.into_iter().map(|pushed| pushed.status);
    let declined = Rejection::Remote("hook declined".to_owned());
    assert_eq!(
        statuses.collect::<Vec<_>>(),
        [PushStatus::Updated, PushStatus::Rejected(declined)],
    );
    let messages = report.messages.to_string();
    assert!(messages.contains("checked refs/heads/no"), "{messages}");
    remote.repository.git(["fsck", "--strict"]);

    let parent = Fixture::empty_directory();
    let destination = parent.join("clone");
    let url = RemoteUrl::parse(remote.server.url("")).expect("a URL");
    clone(&url, &destination, CloneOptions::default(), &remote.session).expect("clone");
    assert!(parent.read("clone/large") == large_file());
}

#[test]
fn a_silent_server_does_not_outlast_a_cancellation() {
    let silent = TcpListener::bind("127.0.0.1:0").expect("bind to a free port");
    let port = silent.local_addr().expect("the port").port();
    let scene = Scene::new(PASSWORD, Script::default());
    let url = format!("ssh://git@127.0.0.1:{port}/x");
    scene.follower.git(["remote", "set-url", "origin", &url]);
    let start = Instant::now();
    let error = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(100));
            scene.session.cancel.cancel();
        });
        scene.fetch().expect_err("cancelled")
    });
    assert!(matches!(error, RemoteError::Cancelled), "{error:?}");
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_program_that_ends_without_a_status_does_not_outlast_a_cancellation() {
    let options = SshOptions {
        is_silent_at_the_end: true,
        ..PASSWORD
    };
    let scene = Scene::new(options, Script::default().with_logins([("git", "right")]));
    let url = scene.server.url("missing");
    scene.follower.git(["remote", "set-url", "origin", &url]);
    let start = Instant::now();
    let error = thread::scope(|scope| {
        scope.spawn(|| {
            scene.server.wait_for("end");
            thread::sleep(Duration::from_millis(100));
            scene.session.cancel.cancel();
        });
        scene.fetch().expect_err("cancelled")
    });
    assert!(matches!(error, RemoteError::Cancelled), "{error:?}");
    assert!(start.elapsed() < Duration::from_secs(3));
}
