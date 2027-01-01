use crate::support::{
    Hooks, HttpServer, Options, Script, bare, encode_base64, environment, follower, open, origin,
    ref_name, refs, session, session_with,
};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    FetchOptions, PushOptions, PushReport, PushSource, PushSpec, PushStatus, Rejection,
    RemoteError, RemoteResult, Session, fetch, push,
};
use pretty_assertions::assert_eq;
use rcgen::{CertifiedKey, generate_simple_self_signed};
use rustls::{ServerConfig, crypto::ring, pki_types::PrivateKeyDer};
use std::{
    env,
    fs::{self, Permissions},
    iter,
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

/// A directory with one repository, `source.git`, that has one commit on `main`.
fn served() -> Fixture {
    let directory = Fixture::empty_directory();
    let work = Fixture::new();
    work.commit_file("file", "1", "one");
    let target = directory.join("source.git");
    work.git([
        "clone",
        "--quiet",
        "--bare",
        ".",
        target.to_str().expect("a temporary path"),
    ]);
    directory
}

fn with_login(directory: &Fixture) -> HttpServer {
    let options = Options {
        login: Some(("user", "right password")),
        ..Options::default()
    };
    HttpServer::with_options(directory.path(), options)
}

fn try_fetch(follower: &Fixture, session: &Session) -> RemoteResult<usize> {
    fetch(&open(follower), &origin(), FetchOptions::default(), session)
        .map(|report| report.updates.len())
}

/// Push the branch `main`.
fn push_to(local: &Fixture, destination: &str, session: &Session) -> PushReport {
    let spec = PushSpec {
        source: Some(PushSource::Ref(ref_name("refs/heads/main"))),
        destination: ref_name(destination),
        force: false,
        expected: None,
    };
    let options = PushOptions::default();
    push(&open(local), &origin(), &[spec], &options, session).expect("push")
}

fn push_main(local: &Fixture, session: &Session) -> PushStatus {
    let report = push_to(local, "refs/heads/main", session);
    let [pushed] = report.refs.as_slice() else {
        panic!("one ref was pushed");
    };
    pushed.status.clone()
}

/// Fetch, commit, push and fetch again, and check what each repository has.
fn go_back_and_forth(url: &str, remote: &Fixture, session: &Session) {
    let local = follower(url);
    assert_eq!(try_fetch(&local, session).expect("fetch"), 1);
    local.git(["reset", "--quiet", "--hard", "origin/main"]);
    local.commit_file("other", "2", "two");
    assert_eq!(push_main(&local, session), PushStatus::Updated);
    let source = remote.join("source.git");
    assert_eq!(
        remote.git_in(&source, ["rev-parse", "main"]),
        local.git(["rev-parse", "main"]),
    );
    remote.git_in(&source, ["fsck", "--strict"]);
    assert_eq!(try_fetch(&local, session).expect("fetch again"), 0);
    local.git(["fsck", "--strict"]);
}

#[test]
fn fetching_and_pushing_work() {
    let directory = served();
    let server = HttpServer::start(directory.path());
    go_back_and_forth(&server.url("source.git"), &directory, &session());
}

#[test]
fn a_server_without_version_two_works() {
    let directory = served();
    let options = Options {
        is_old: true,
        ..Options::default()
    };
    let server = HttpServer::with_options(directory.path(), options);
    go_back_and_forth(&server.url("source.git"), &directory, &session());
}

#[test]
fn a_hook_on_the_server_refuses_with_a_reason() {
    let directory = served();
    let hooks = directory.join("source.git/hooks");
    Hooks::install(&hooks, "pre-receive", "echo no pushes today; exit 1");
    let server = HttpServer::start(directory.path());
    let local = follower(&server.url("source.git"));
    local.commit_file("other", "2", "two");
    let report = push_to(&local, "refs/heads/new", &session());
    let declined = Rejection::Remote("pre-receive hook declined".to_owned());
    let statuses = report.refs.iter().map(|pushed| &pushed.status);
    assert_eq!(
        statuses.collect::<Vec<_>>(),
        [&PushStatus::Rejected(declined)],
    );
    let messages = report.messages.to_string();
    assert!(messages.contains("no pushes today"), "{messages}");
    assert!(!refs(&local).contains("origin/new"));
}

/// A body of this size is not held in memory.
#[test]
fn a_large_push_is_sent_in_chunks() {
    let directory = served();
    let server = HttpServer::start(directory.path());
    let local = follower(&server.url("source.git"));
    try_fetch(&local, &session()).expect("fetch");
    local.git(["reset", "--quiet", "--hard", "origin/main"]);
    let noise = (0..400_000_u64)
        .map(|index| index.wrapping_mul(0x9e37_79b9_7f4a_7c15))
        .flat_map(u64::to_le_bytes)
        .collect::<Vec<_>>();
    local.commit_file("noise", noise, "noise");
    assert_eq!(push_main(&local, &session()), PushStatus::Updated);
    directory.git_in(&directory.join("source.git"), ["fsck", "--strict"]);
    let is_chunked = server
        .requests()
        .iter()
        .any(|request| request.headers.contains_key("transfer-encoding"));
    assert!(is_chunked);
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
             test \"$1\" != get || printf 'username=user\\npassword={password}\\n'; }}; f",
            log = log.display(),
        );
        self.repository
            .git(["config", "credential.helper", &helper]);
    }

    fn log(&self) -> PathBuf {
        self.repository.join("log")
    }

    /// What the helper was called with since the last time.
    fn calls(&self) -> String {
        let calls = fs::read_to_string(self.log()).expect("the helper ran");
        fs::remove_file(self.log()).expect("remove the log");
        calls
    }
}

#[test]
fn a_credential_helper_is_asked_first_and_told_the_outcome() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    let helper = Helper { repository: &local };
    helper.knows("right password");
    let script = Script::default();
    let outcome = try_fetch(&local, &session_with(script.clone()));
    assert_eq!(outcome.expect("fetch"), 1);
    assert_eq!(script.questions(), [""; 0]);
    let asked = format!("protocol=http\nhost={}\n", server.address());
    let told = format!("{asked}username=user\npassword=right password\n");
    let calls = helper.calls();
    let (get, store) = calls.split_once("store\n").expect("it was told");
    assert!(get.starts_with(&format!("get\n{asked}")), "{get}");
    assert!(store.starts_with(&told), "{store}");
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
fn a_credential_helper_is_told_that_its_password_is_wrong() {
    let directory = served();
    let server = with_login(&directory);
    let local = follower(&server.url("source.git"));
    let helper = Helper { repository: &local };
    helper.knows("outdated");
    let script = Script::default().with_logins([("user", "right password")]);
    try_fetch(&local, &session_with(script.clone())).expect("fetch");
    assert_eq!(script.questions(), ["password of user again"]);
    let calls = helper.calls();
    let order = ["get\n", "erase\n", "store\n"].map(|call| calls.find(call));
    assert!(
        order.is_sorted() && order.iter().all(Option::is_some),
        "{calls}",
    );
}

#[test]
fn a_redirect_is_followed_for_the_first_request_and_kept() {
    let directory = served();
    let server = HttpServer::start(directory.path());
    go_back_and_forth(&server.url("moved/source.git"), &directory, &session());
    let posts = server
        .requests()
        .into_iter()
        .filter(|request| request.method == "POST")
        .collect::<Vec<_>>();
    assert!(!posts.is_empty());
    assert!(posts.iter().all(|post| !post.target.starts_with("/moved")));
}

#[test]
fn a_repository_that_is_not_there_is_named() {
    let directory = served();
    let server = HttpServer::start(directory.path());
    let url = server.url("other.git");
    assert!(matches!(
        try_fetch(&follower(&url), &session()),
        Err(RemoteError::RepositoryNotFound { url: named }) if named == url,
    ));
}

#[test]
fn a_port_without_a_server_refuses_the_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind to a free port");
    let address = listener.local_addr().expect("the address").to_string();
    drop(listener);
    assert!(matches!(
        try_fetch(&follower(&format!("http://{address}/source.git")), &session()),
        Err(RemoteError::ConnectionRefused { address: named }) if named == address,
    ));
}

#[test]
fn the_server_learns_what_the_configuration_says_and_nothing_else() {
    let directory = served();
    let server = HttpServer::start(directory.path());
    let local = follower(&server.url("source.git"));
    local.git(["config", "http.extraHeader", "X-Everywhere: yes"]);
    let here = format!("http.{}.extraHeader", server.url(""));
    local.git(["config", &here, "X-Here: yes"]);
    local.git([
        "config",
        "http.http://elsewhere/.extraHeader",
        "X-Elsewhere: yes",
    ]);
    try_fetch(&local, &session()).expect("fetch");
    let agent = format!("gitgrs/{}", env!("CARGO_PKG_VERSION"));
    for request in server.requests() {
        assert_eq!(request.headers.get("user-agent"), Some(&agent));
        assert!(request.headers.contains_key("x-here"));
        assert!(!request.headers.contains_key("x-elsewhere"));
    }
    local.git(["config", "http.userAgent", "custom"]);
    try_fetch(&local, &session()).expect("fetch again");
    let last = server.requests().pop().expect("a request");
    assert_eq!(
        last.headers.get("user-agent").map(String::as_str),
        Some("custom"),
    );
}

fn session_in<const COUNT: usize>(variables: [(&str, String); COUNT]) -> Session {
    Session {
        environment: environment(variables),
        ..session()
    }
}

/// Only the proxy could find a host of this name.
#[test]
fn a_proxy_is_used_unless_the_host_is_excluded() {
    let directory = served();
    let server = HttpServer::start(directory.path());
    let url = "http://gitgrs.invalid/source.git";
    let proxy = format!("http://user:secret@{}", server.address());
    let through_proxy = session_in([("http_proxy", proxy.clone())]);
    assert_eq!(try_fetch(&follower(url), &through_proxy).expect("fetch"), 1);
    let request = server.requests().pop().expect("a request");
    assert!(request.target.starts_with(url), "{request:?}");
    let login = format!("Basic {}", encode_base64("user:secret"));
    assert_eq!(request.headers.get("proxy-authorization"), Some(&login));
    let count = server.requests().len();
    let local = follower(&server.url("source.git"));
    let unusable = ("http_proxy", "http://127.0.0.1:1".to_owned());
    let excluded = session_in([unusable.clone(), ("no_proxy", "127.0.0.1".to_owned())]);
    assert_eq!(try_fetch(&local, &excluded).expect("fetch"), 1);
    assert!(server.requests().len() > count);
    local.git(["config", "http.proxy", &proxy]);
    let configured = session_in([unusable]);
    assert_eq!(try_fetch(&local, &configured).expect("fetch"), 0);
}

#[test]
fn a_certificate_has_to_be_trusted() {
    let directory = served();
    let CertifiedKey { cert, signing_key } =
        generate_simple_self_signed(["127.0.0.1".to_owned()]).expect("make a certificate");
    let key = PrivateKeyDer::try_from(signing_key.serialize_der()).expect("a key");
    #[expect(deprecated, reason = "the other provider does not link statically")]
    let provider = Arc::new(ring::default_provider());
    let tls = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("the default versions")
        .with_no_client_auth()
        .with_single_cert(vec![cert.der().clone()], key)
        .expect("the key fits");
    let options = Options {
        tls: Some(Arc::new(tls)),
        ..Options::default()
    };
    let server = HttpServer::with_options(directory.path(), options);
    let local = follower(&server.url("source.git"));
    let outcome = try_fetch(&local, &session());
    assert!(
        matches!(&outcome, Err(RemoteError::Certificate { host, .. }) if host == "127.0.0.1"),
        "{outcome:?}",
    );
    directory.write("ca.pem", cert.pem());
    let file = directory.join("ca.pem");
    let file = file.to_str().expect("a temporary path");
    local.git(["config", "http.sslCAInfo", file]);
    assert_eq!(try_fetch(&local, &session()).expect("fetch"), 1);
    local.git(["config", "--unset", "http.sslCAInfo"]);
    local.git(["config", "http.sslVerify", "false"]);
    assert_eq!(try_fetch(&local, &session()).expect("fetch"), 0);
}

#[test]
fn a_cancellation_ends_the_wait_for_an_answer() {
    let directory = served();
    let server = HttpServer::start(directory.path());
    let local = follower(&server.url("silent/source.git"));
    let session = session();
    let (outcome, waited) = thread::scope(|scope| {
        let canceller = scope.spawn(|| {
            while server.requests().is_empty() {
                thread::sleep(Duration::from_millis(5));
            }
            session.cancel.cancel();
            Instant::now()
        });
        let outcome = try_fetch(&local, &session);
        (outcome, canceller.join().expect("no panic").elapsed())
    });
    assert!(
        matches!(outcome, Err(RemoteError::Cancelled)),
        "{outcome:?}",
    );
    assert!(waited < Duration::from_secs(1), "{waited:?}");
    assert_eq!(refs(&local), "");
}

#[test]
fn the_server_explains_why_it_refuses_a_push() {
    let directory = served();
    let source = directory.join("source.git");
    directory.write(
        "source.git/hooks/pre-receive",
        "#!/bin/sh\necho 'no push today' >&2\nexit 1\n",
    );
    directory.git_in(&source, ["config", "core.hooksPath", "hooks"]);
    let hook = source.join("hooks/pre-receive");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(hook, mode).expect("make it executable");
    let server = HttpServer::start(directory.path());
    let local = follower(&server.url("source.git"));
    local.commit_file("file", "ours", "ours");
    local.git(["branch", "-M", "topic"]);
    let spec = PushSpec {
        source: Some(PushSource::Ref(ref_name("refs/heads/topic"))),
        destination: ref_name("refs/heads/topic"),
        force: false,
        expected: None,
    };
    let report = push(
        &open(&local),
        &origin(),
        &[spec],
        &PushOptions::default(),
        &session(),
    )
    .expect("the push itself works");
    assert_eq!(report.messages, "no push today\n");
    let reasons = report
        .rejected()
        .map(|(_, rejection)| rejection.to_string())
        .collect::<Vec<_>>();
    assert_eq!(reasons, ["the server refused: pre-receive hook declined"]);
}

#[test]
fn an_empty_repository_takes_a_first_push() {
    let directory = Fixture::empty_directory();
    let empty = bare();
    let target = directory.join("source.git");
    directory.git([
        "clone",
        "--quiet",
        "--bare",
        empty.path().to_str().expect("a temporary path"),
        target.to_str().expect("a temporary path"),
    ]);
    let server = HttpServer::start(directory.path());
    let local = follower(&server.url("source.git"));
    assert_eq!(try_fetch(&local, &session()).expect("fetch"), 0);
    local.commit_file("file", "1", "one");
    assert_eq!(push_main(&local, &session()), PushStatus::Updated);
    directory.git_in(&target, ["fsck", "--strict"]);
}
