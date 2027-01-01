mod password;
mod refusal;

use crate::support::{
    Hooks, HttpServer, Options, bare, encode_base64, environment, follower, noise, open, origin,
    ref_name, refs, session,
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
    fs,
    path::Path,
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

fn try_fetch(follower: &Fixture, session: &Session) -> RemoteResult<usize> {
    fetch(&open(follower), &origin(), FetchOptions::default(), session)
        .map(|report| report.updates.len())
}

/// Push the branch `main`.
fn try_push(local: &Fixture, destination: &str, session: &Session) -> RemoteResult<PushReport> {
    let spec = PushSpec {
        source: Some(PushSource::Ref(ref_name("refs/heads/main"))),
        destination: ref_name(destination),
        force: false,
        expected: None,
    };
    let options = PushOptions::default();
    push(&open(local), &origin(), &[spec], &options, session)
}

fn push_main(local: &Fixture, session: &Session) -> PushStatus {
    let report = try_push(local, "refs/heads/main", session).expect("push");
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
fn one_connection_serves_every_request_of_an_operation() {
    let directory = served();
    let options = Options {
        keeps_open: true,
        ..Options::default()
    };
    let server = HttpServer::with_options(directory.path(), options);
    let local = follower(&server.url("source.git"));
    assert_eq!(try_fetch(&local, &session()).expect("fetch"), 1);
    assert!(server.requests().len() > 1);
    assert_eq!(server.connections(), 1);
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
    let report = try_push(&local, "refs/heads/new", &session()).expect("push");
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

fn has_chunks(server: &HttpServer) -> bool {
    let requests = server.requests();
    let mut headers = requests.iter().map(|request| &request.headers);
    headers.any(|headers| headers.contains_key("transfer-encoding"))
}

/// A body of this size is not held in memory.
#[test]
fn a_large_push_is_sent_in_chunks() {
    let directory = served();
    let server = HttpServer::start(directory.path());
    let local = follower(&server.url("source.git"));
    try_fetch(&local, &session()).expect("fetch");
    local.git(["reset", "--quiet", "--hard", "origin/main"]);
    local.commit_file("noise", noise(3_000_000), "noise");
    assert_eq!(push_main(&local, &session()), PushStatus::Updated);
    directory.git_in(&directory.join("source.git"), ["fsck", "--strict"]);
    assert!(has_chunks(&server));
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
    local.git(["config", "http.sslCAInfo", "/missing.pem"]);
    let error = try_fetch(&local, &session()).expect_err("there is no such file");
    assert!(
        matches!(&error, RemoteError::File { path, .. } if path == Path::new("/missing.pem")),
        "{error:?}",
    );
    let by_variable = session_in([("GIT_SSL_CAINFO", file.to_owned())]);
    assert_eq!(try_fetch(&local, &by_variable).expect("fetch"), 0);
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
