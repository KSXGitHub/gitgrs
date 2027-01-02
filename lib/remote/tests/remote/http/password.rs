use super::{go_back_and_forth, has_chunks, push_main, served, try_fetch, try_push};
use crate::support::{
    HttpServer, Options, Refusal, Script, follower, noise, session, session_with,
};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    CloneOptions, HostDecision, HostKeyRequest, PassphraseRequest, PasswordAnswer, PasswordRequest,
    Prompt, PushStatus, RemoteError, RemoteUrl, Secret, clone,
};
use pretty_assertions::assert_eq;
use std::{
    env,
    fs::{self, Permissions},
    iter,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    thread,
    time::Duration,
};

const LOGIN: Option<(&str, &str)> = Some(("user", "right password"));

fn with_login(directory: &Fixture) -> HttpServer {
    let options = Options {
        login: LOGIN,
        ..Options::default()
    };
    HttpServer::with_options(directory.path(), options)
}

/// The user takes long enough to answer for a server to close the connection.
struct Slow(Script);

impl Prompt for Slow {
    fn user_password(&self, request: &PasswordRequest) -> Option<PasswordAnswer> {
        thread::sleep(Duration::from_millis(200));
        self.0.user_password(request)
    }

    fn passphrase(&self, request: &PassphraseRequest) -> Option<Secret> {
        self.0.passphrase(request)
    }

    fn trust_host(&self, request: &HostKeyRequest) -> HostDecision {
        self.0.trust_host(request)
    }
}

#[test]
fn a_connection_that_ended_while_the_user_typed_is_replaced() {
    let directory = served();
    let options = Options {
        login: LOGIN,
        hangs_up: true,
        ..Options::default()
    };
    let server = HttpServer::with_options(directory.path(), options);
    let prompt = Slow(Script::default().with_logins([("user", "right password")]));
    let local = follower(&server.url("source.git"));
    assert_eq!(try_fetch(&local, &session_with(prompt)).expect("fetch"), 1);
}

/// The body of the push could not be sent again after the question.
#[test]
fn a_large_push_waits_for_the_password() {
    let directory = served();
    let options = Options {
        login: LOGIN,
        shows_refs: true,
        ..Options::default()
    };
    let server = HttpServer::with_options(directory.path(), options);
    let script = Script::default().with_logins([("user", "wrong"), ("user", "right password")]);
    let session = session_with(script.clone());
    let local = follower(&server.url("source.git"));
    local.git([
        "fetch",
        "--quiet",
        directory.join("source.git").to_str().expect("a path"),
        "main",
    ]);
    local.git(["reset", "--quiet", "--hard", "FETCH_HEAD"]);
    local.commit_file("noise", noise(3_000_000), "noise");
    assert_eq!(push_main(&local, &session), PushStatus::Updated);
    assert!(has_chunks(&server));
    try_fetch(&local, &session).expect("fetch with the same password");
    assert_eq!(script.questions().len(), 2);
}

#[test]
fn a_refused_password_is_asked_for_again_and_a_right_one_is_remembered() {
    let directory = served();
    let server = with_login(&directory);
    let script = Script::default().with_logins([("user", "wrong"), ("user", "right password")]);
    let session = session_with(script.clone());
    let local = follower(&server.url("source.git"));
    assert_eq!(try_fetch(&local, &session).expect("fetch"), 1);
    let questions = ["password of anyone", "password of user again"];
    assert_eq!(script.questions(), questions);
    assert_eq!(try_fetch(&local, &session).expect("fetch again"), 0);
    assert_eq!(script.questions(), questions);
}

#[test]
fn a_password_that_is_not_to_be_remembered_is_for_one_fetch() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    let log = local.join("log");
    let helper = format!("!echo >> '{}'", log.display());
    local.git(["config", "credential.helper", &helper]);
    let wrong = ("user", "wrong");
    let right = ("user", "right password");
    let script = Script::default().with_logins([right, wrong, right]);
    let session = session_with(script.clone().for_one_operation());
    assert_eq!(try_fetch(&local, &session).expect("fetch"), 1);
    let question = "password of anyone, also for the helpers";
    assert_eq!(script.questions(), [question]);
    // A tag of a commit that is known already takes a connection of its own.
    let source = directory.join("source.git");
    for (key, value) in [("user.name", "A"), ("user.email", "a@example.com")] {
        directory.git_in(&source, ["config", key, value]);
    }
    directory.git_in(&source, ["tag", "--annotate", "--message=one", "one"]);
    assert_eq!(try_fetch(&local, &session).expect("fetch the tag"), 1);
    assert_eq!(
        script.questions(),
        [
            question,
            question,
            "password of user again, also for the helpers",
        ],
    );
    let calls = fs::read_to_string(log).expect("the helper ran");
    assert_eq!(calls, "get\n".repeat(3));
}

#[test]
fn every_push_and_clone_asks_for_a_password_that_is_not_remembered() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    local.commit_file("file", "1", "one");
    let script = Script::default().with_logins([("user", "right password"); 4]);
    let session = session_with(script.clone().for_one_operation());
    let url = RemoteUrl::parse(server.url("source.git")).expect("a URL");
    let clones = Fixture::empty_directory();
    for name in ["first", "second"] {
        try_push(&local, "refs/heads/topic", &session).expect("push");
        let options = CloneOptions::default();
        clone(&url, &clones.join(name), options, &session).expect("clone");
    }
    assert_eq!(script.questions(), ["password of anyone"; 4]);
}

#[test]
fn a_remembered_password_that_has_changed_is_asked_for_again() {
    let directory = served();
    let server = with_login(&directory);
    let script = Script::default().with_logins([("user", "right password"), ("user", "new")]);
    let session = session_with(script.clone());
    let local = follower(&server.url("source.git"));
    try_fetch(&local, &session).expect("fetch");
    server.change_login(("user", "new"));
    try_fetch(&local, &session).expect("fetch with the new password");
    try_fetch(&local, &session).expect("fetch again");
    assert_eq!(
        script.questions(),
        ["password of anyone", "password of user again"],
    );
}

/// The push finds out before it sends the objects.
#[test]
fn a_user_who_gives_no_password_cancels_a_large_push() {
    let directory = served();
    let options = Options {
        login: LOGIN,
        shows_refs: true,
        ..Options::default()
    };
    let server = HttpServer::with_options(directory.path(), options);
    let local = follower(&server.url("source.git"));
    local.commit_file("noise", noise(3_000_000), "noise");
    let error = try_push(&local, "refs/heads/topic", &session()).expect_err("no password");
    assert!(
        matches!(error, RemoteError::AuthenticationCancelled { .. }),
        "{error:?}",
    );
}

#[test]
fn a_question_names_the_user_that_was_refused_before_the_configured_one() {
    let directory = served();
    let server = with_login(&directory);
    let logins = [
        ("other", "wrong"),
        ("", "wrong"),
        ("user", "right password"),
    ];
    let script = Script::default().with_logins(logins);
    let local = follower(&server.url("source.git"));
    local.git(["config", "credential.username", "configured"]);
    try_fetch(&local, &session_with(script.clone())).expect("fetch");
    assert_eq!(
        script.questions(),
        [
            "password of configured",
            "password of other again",
            "password of configured again",
        ],
    );
}

#[test]
fn a_user_who_gives_no_password_cancels() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    assert!(matches!(
        try_fetch(&local, &session()),
        Err(RemoteError::AuthenticationCancelled { .. }),
    ));
    let script = Script::default().with_logins([("user", "wrong")]);
    assert!(matches!(
        try_fetch(&local, &session_with(script)),
        Err(RemoteError::AuthenticationFailed { .. }),
    ));
}

#[test]
fn a_password_in_the_url_is_used_and_not_shown() {
    let directory = served();
    let server = with_login(&directory);
    let url = format!(
        "http://user:right%20password@{}/source.git",
        server.address(),
    );
    go_back_and_forth(&url, &directory, &session());
    let url = url.replace("right", "secret");
    let error = try_fetch(&follower(&url), &session()).expect_err("it is wrong");
    assert!(matches!(error, RemoteError::AuthenticationFailed { .. }));
    assert!(!format!("{error} {error:?}").contains("secret"));
}

/// A credential helper that writes down what it is called with, and knows one
/// password.
struct Helper<'a> {
    repository: &'a Fixture,
}

impl Helper<'_> {
    fn knows(&self, password: &str) {
        let log = self.log();
        let helper = format!(
            "!f() {{ echo \"$1\" >> '{log}'; cat >> '{log}'; \
             test \"$1\" != get || printf 'username=user\\npassword={password}\\nquit=1\\n'; \
             }}; f",
            log = log.display(),
        );
        self.repository
            .git(["config", "credential.helper", &helper]);
    }

    fn log(&self) -> PathBuf {
        self.repository.join("log")
    }

    /// What the helper was called with, without the blank lines.
    fn calls(&self) -> String {
        let calls = fs::read_to_string(self.log()).expect("the helper ran");
        calls.replace("\n\n", "\n")
    }
}

#[test]
fn a_credential_helper_is_asked_first_and_told_the_outcome() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    let helper = Helper { repository: &local };
    helper.knows("right password");
    local.git(["config", "credential.useHttpPath", "true"]);
    let script = Script::default();
    let outcome = try_fetch(&local, &session_with(script.clone()));
    assert_eq!(outcome.expect("fetch"), 1);
    assert_eq!(script.questions(), [""; 0]);
    let asked = format!(
        "path=source.git\nprotocol=http\nhost={}\n",
        server.address(),
    );
    assert_eq!(
        helper.calls(),
        format!("get\n{asked}store\n{asked}username=user\npassword=right password\n"),
    );
}

/// git would start `git credential-known`, which finds the program in the same way.
#[test]
fn a_credential_helper_can_be_the_name_of_a_program_on_the_path() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    local.git(["config", "credential.helper", "known --user=user"]);
    let program = "#!/bin/sh\necho \"$1\" | sed -n 's/^--user=/username=/p'\n\
                   echo 'password=right password'\n";
    local.write("not a program/git-credential-known", program);
    local.write("it's here/git-credential-known", program);
    let executable = Permissions::from_mode(0o755);
    fs::set_permissions(local.join("it's here/git-credential-known"), executable)
        .expect("make it a program");
    let mut session = session();
    let usual = env::var_os("PATH").expect("tests run with a path");
    let directories = [local.join("not a program"), local.join("it's here")]
        .into_iter()
        .chain(env::split_paths(&usual));
    let path = env::join_paths(directories).expect("no colon");
    session.environment = iter::once(("PATH", path)).collect();
    assert_eq!(try_fetch(&local, &session).expect("fetch"), 1);
}

#[test]
fn a_credential_helper_that_fails_is_passed_over() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    local.git(["config", "credential.helper", "!false"]);
    let knows = r"!printf 'username=user\npassword=right password\n' #";
    local.git(["config", "--add", "credential.helper", knows]);
    assert_eq!(try_fetch(&local, &session()).expect("fetch"), 1);
}

#[test]
fn a_credential_helper_can_forbid_every_further_question() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    local.git(["config", "credential.helper", "!echo quit=1 #"]);
    let knows = r"!printf 'username=user\npassword=right password\n' #";
    local.git(["config", "--add", "credential.helper", knows]);
    let script = Script::default().with_logins([("user", "right password")]);
    let outcome = try_fetch(&local, &session_with(script.clone()));
    assert!(
        matches!(outcome, Err(RemoteError::AuthenticationCancelled { .. })),
        "{outcome:?}",
    );
    assert_eq!(script.questions(), [""; 0]);
}

#[test]
fn a_credential_helper_is_told_that_its_password_is_wrong() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    let helper = Helper { repository: &local };
    helper.knows("outdated");
    let script = Script::default().with_logins([("user", "right password")]);
    try_fetch(&local, &session_with(script.clone())).expect("fetch");
    assert_eq!(
        script.questions(),
        ["password of user again, also for the helpers"],
    );
    let asked = format!("protocol=http\nhost={}\n", server.address());
    let told = |password| format!("{asked}username=user\npassword={password}\n");
    assert_eq!(
        helper.calls(),
        format!(
            "get\n{asked}erase\n{}store\n{}",
            told("outdated"),
            told("right password"),
        ),
    );
}

/// What a server with a password says to the right one.
fn with_refusal(directory: &Fixture, refusal: Refusal) -> HttpServer {
    let options = Options {
        login: LOGIN,
        refusal: Some(refusal),
        ..Options::default()
    };
    HttpServer::with_options(directory.path(), options)
}

#[test]
fn a_password_is_neither_kept_nor_dropped_after_a_failure() {
    let directory = served();
    for (status, content_type) in [
        ("403 Forbidden", "text/plain"),
        ("404 Not Found", "text/plain"),
        ("500 Oops", "text/plain"),
        ("200 OK", "text/html"),
    ] {
        let refusal = Refusal {
            status,
            content_type,
            body: "",
        };
        let server = with_refusal(&directory, refusal);
        for path in ["source.git", "moved/source.git"] {
            let local = follower(&server.url(path));
            let helper = Helper { repository: &local };
            helper.knows("right password");
            try_fetch(&local, &session()).expect_err("refused");
            let asked = format!("get\nprotocol=http\nhost={}\n", server.address());
            assert_eq!(helper.calls(), asked, "{status} {path}");
        }
    }
}

#[test]
fn a_typed_password_is_not_remembered_after_a_failure() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("other.git"));
    let login = ("user", "right password");
    let script = Script::default().with_logins([login, login]);
    let session = session_with(script.clone());
    for _ in 0..2 {
        let error = try_fetch(&local, &session).expect_err("there is no such repository");
        assert!(matches!(error, RemoteError::RepositoryNotFound { .. }));
    }
    assert_eq!(script.questions(), ["password of anyone"; 2]);
}

#[test]
fn a_password_is_kept_after_a_redirect_to_a_server_that_needs_none() {
    let directory = served();
    let new = HttpServer::start(directory.path());
    let options = Options {
        login: LOGIN,
        new_address: new.url("").trim_end_matches('/').to_owned(),
        ..Options::default()
    };
    let old = HttpServer::with_options(directory.path(), options);
    let local = follower(&old.url("moved/source.git"));
    let helper = Helper { repository: &local };
    helper.knows("right password");
    assert_eq!(try_fetch(&local, &session()).expect("fetch"), 1);
    let asked = format!("protocol=http\nhost={}\n", old.address());
    assert_eq!(
        helper.calls(),
        format!("get\n{asked}store\n{asked}username=user\npassword=right password\n"),
    );
    let requests = new.requests();
    assert!(!requests.is_empty());
    assert!(
        requests
            .iter()
            .all(|request| !request.headers.contains_key("authorization")),
    );
}

const MAIN: &str = "refs/heads/main";
const WRITER: (&str, &str) = ("writer", "may push");

/// A server where the user of [`LOGIN`] can only fetch.
fn with_reader(directory: &Fixture, denies_late: bool) -> HttpServer {
    let options = Options {
        login: LOGIN,
        push_login: Some(WRITER),
        denies_late,
        ..Options::default()
    };
    HttpServer::with_options(directory.path(), options)
}

/// Commit something on top of what was fetched, of at least `size` bytes.
fn commit_on_top(local: &Fixture, size: usize) {
    local.git(["reset", "--quiet", "--hard", "origin/main"]);
    local.commit_file("noise", noise(size), "noise");
}

#[test]
fn another_password_is_asked_for_if_the_remembered_one_may_not_push() {
    for (denies_late, size) in [(false, 10), (true, 10), (true, 3_000_000)] {
        let directory = served();
        let server = with_reader(&directory, denies_late);
        let local = follower(&server.url("source.git"));
        let script = Script::default().with_logins([("user", "right password"), WRITER]);
        let session = session_with(script.clone());
        try_fetch(&local, &session).expect("fetch");
        commit_on_top(&local, size);
        assert_eq!(push_main(&local, &session), PushStatus::Updated);
        let questions = [
            "password of anyone",
            "password of user, who may not do that",
        ];
        assert_eq!(script.questions(), questions, "{denies_late} {size}");
        local.commit_file("noise", noise(size + 1), "more noise");
        assert_eq!(push_main(&local, &session), PushStatus::Updated);
        assert_eq!(script.questions(), questions, "{denies_late} {size}");
    }
}

#[test]
fn a_user_who_may_not_push_either_is_not_asked_again_in_the_same_push() {
    let directory = served();
    let server = with_reader(&directory, false);
    let local = follower(&server.url("source.git"));
    let reader = ("user", "right password");
    let script = Script::default().with_logins([reader, reader, reader]);
    let session = session_with(script.clone());
    try_fetch(&local, &session).expect("fetch");
    commit_on_top(&local, 10);
    for count in [2, 3] {
        let error = try_push(&local, MAIN, &session).expect_err("the user can only fetch");
        assert!(matches!(&error, RemoteError::Server { message } if message == "read only"));
        assert_eq!(script.questions().len(), count);
    }
    // Nobody answers any more, and the password is still right for this.
    try_push(&local, MAIN, &session).expect_err("the user can only fetch");
    assert_eq!(script.questions().len(), 4);
    try_fetch(&local, &session).expect("fetch");
    assert_eq!(script.questions().len(), 4);
}

/// git leaves the helpers alone after such an answer as well.
#[test]
fn a_helper_keeps_a_password_that_may_not_push_until_there_is_a_better_one() {
    let directory = served();
    let server = with_reader(&directory, false);
    let local = follower(&server.url("source.git"));
    let helper = Helper { repository: &local };
    helper.knows("right password");
    try_fetch(&local, &session()).expect("fetch");
    commit_on_top(&local, 10);
    let asked = format!("protocol=http\nhost={}\n", server.address());
    let fetched = helper.calls();
    let get = format!("get\n{asked}");
    try_push(&local, MAIN, &session()).expect_err("nobody answers");
    assert_eq!(helper.calls(), format!("{fetched}{get}"));
    let by_git = local.try_git_in(local.path(), ["push", "--quiet", "origin", "main"]);
    assert!(!by_git.status.success());
    assert!(!helper.calls().contains("erase"), "{}", helper.calls());
    let before = helper.calls();
    let script = Script::default().with_logins([WRITER]);
    assert_eq!(
        push_main(&local, &session_with(script)),
        PushStatus::Updated,
    );
    let (user, password) = WRITER;
    let stored = format!("store\n{asked}username={user}\npassword={password}\n");
    assert_eq!(helper.calls(), format!("{before}{get}{stored}"));
}

#[test]
fn a_wrong_password_after_one_that_may_not_push_is_called_wrong() {
    let directory = served();
    let server = with_reader(&directory, false);
    let local = follower(&server.url("source.git"));
    let (user, _) = WRITER;
    let logins = [("user", "right password"), (user, "wrong"), WRITER];
    let script = Script::default().with_logins(logins);
    let session = session_with(script.clone());
    try_fetch(&local, &session).expect("fetch");
    commit_on_top(&local, 10);
    assert_eq!(push_main(&local, &session), PushStatus::Updated);
    assert_eq!(
        script.questions(),
        [
            "password of anyone",
            "password of user, who may not do that",
            "password of writer again",
        ],
    );
}
