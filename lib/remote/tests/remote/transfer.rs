use crate::support::{HttpServer, Options, bare, noise, open, origin, ref_name, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    CloneOptions, FetchOptions, PushOptions, PushSource, PushSpec, PushStatus, RemoteError,
    RemoteUrl, clone, fetch, push,
};
use pretty_assertions::assert_eq;
use std::{
    fmt::Write as _,
    thread,
    time::{Duration, Instant},
};

const COMMITS: usize = 4000;

/// A repository with a long history, in which each commit changes one of many
/// files.
fn with_long_history() -> Fixture {
    let fixture = bare();
    let mut script = String::from("feature done\n");
    for number in 1..=COMMITS {
        let content = format!("the content of commit {number}\n").repeat(20);
        let message = format!("commit {number}");
        write!(
            script,
            "commit refs/heads/main\ncommitter A <a@example.com> {number} +0000\n\
             data {}\n{message}\nM 644 inline dir{}/file{}\ndata {}\n{content}\n",
            message.len(),
            number % 7,
            number % 97,
            content.len(),
        )
        .expect("write to memory");
    }
    script.push_str("done\n");
    fixture.write("script", script);
    fixture.git([
        "-c",
        "alias.import=!git fast-import --quiet < script",
        "import",
    ]);
    fixture
}

fn main_to_main() -> PushSpec {
    PushSpec {
        source: Some(PushSource::Ref(ref_name("refs/heads/main"))),
        destination: ref_name("refs/heads/main"),
        force: false,
        expected: None,
    }
}

/// Bring `source` to `url`, from there to a third repository, and compare.
fn round_trip(source: &Fixture, url: &str) {
    source.git(["remote", "add", "origin", url]);
    let report = push(
        &open(source),
        &origin(),
        &[main_to_main()],
        &PushOptions::default(),
        &session(),
    );
    let report = report.expect("push");
    assert_eq!(report.refs[0].status, PushStatus::Updated);
    source.git(["remote", "remove", "origin"]);

    let destination = Fixture::empty_directory();
    let path = destination.path().join("clone");
    let url = RemoteUrl::parse(url).expect("a URL");
    let session = session();
    let options = CloneOptions { bare: true };
    clone(&url, &path, options, &session).expect("clone");
    let count = destination.git(["-C", "clone", "rev-list", "--count", "main"]);
    assert_eq!(count, COMMITS.to_string());
    destination.git(["-C", "clone", "fsck", "--strict"]);
    let fraction = session.progress.fraction().expect("the size is known");
    assert_eq!(fraction.get(), 1.0);
}

#[test]
fn a_long_history_survives_a_round_trip() {
    let source = with_long_history();
    let local = bare();
    round_trip(&source, local.path().to_str().expect("a temporary path"));
    let served = bare();
    let server = HttpServer::start(served.path());
    round_trip(&source, &server.url(""));
}

#[test]
fn a_clone_from_a_server_without_version_two_is_complete() {
    let source = Fixture::new();
    source.git(["checkout", "--quiet", "-b", "other"]);
    source.commit_file("file", "1", "one");
    let options = Options {
        is_old: true,
        ..Options::default()
    };
    let server = HttpServer::with_options(source.path(), options);
    let destination = Fixture::empty_directory();
    let path = destination.path().join("clone");
    let url = RemoteUrl::parse(server.url(".git")).expect("a URL");
    clone(&url, &path, CloneOptions::default(), &session()).expect("clone");
    let status = destination.git(["-C", "clone", "status", "--short", "--branch"]);
    assert_eq!(status, "## other...origin/other");
}

#[test]
fn a_cancelled_clone_ends_in_the_middle_of_the_transfer_and_leaves_nothing() {
    let source = Fixture::new();
    source.commit_file("large", noise(200_000), "large");
    let server = HttpServer::start(source.path());
    let parent = Fixture::empty_directory();
    let destination = parent.path().join("new").join("clone");
    let url = RemoteUrl::parse(server.url("stalling/.git")).expect("a URL");
    let session = session();
    let (error, cancelled) = thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            while session.progress.done() == 0 {
                thread::sleep(Duration::from_millis(5));
            }
            session.cancel.cancel();
            Instant::now()
        });
        let error = clone(&url, &destination, CloneOptions::default(), &session);
        (error, watcher.join().expect("no panic"))
    });
    assert!(
        matches!(error, Err(RemoteError::Cancelled)),
        "{:?}",
        error.err(),
    );
    assert!(cancelled.elapsed() < Duration::from_secs(2));
    assert!(!parent.path().join("new").exists());
}

/// Both sides have to measure the ids, the pack and the empty ids by the other
/// hash.
#[test]
fn repositories_with_longer_object_ids_work_as_well() {
    let init = ["init", "--quiet", "--object-format=sha256"];
    let source = Fixture::empty_directory();
    source.git(init);
    source.git(["config", "user.name", "A"]);
    source.git(["config", "user.email", "a@example.com"]);
    source.git(["checkout", "--quiet", "-B", "main"]);
    source.commit_file("dir/file", "1", "one");
    let served = Fixture::empty_directory();
    served.git([&init[..], &["--bare"]].concat());
    let server = HttpServer::start(served.path());
    source.git(["remote", "add", "origin", &server.url("")]);
    let specs = [main_to_main()];
    let options = PushOptions::default();
    let report = push(&open(&source), &origin(), &specs, &options, &session()).expect("push");
    assert_eq!(report.refs[0].status, PushStatus::Updated);
    served.git(["fsck", "--strict"]);

    let reader = Fixture::empty_directory();
    reader.git(init);
    reader.git(["remote", "add", "origin", &server.url("")]);
    let options = FetchOptions::default();
    fetch(&open(&reader), &origin(), options, &session()).expect("fetch");
    assert_eq!(
        reader.git(["rev-parse", "origin/main"]),
        source.git(["rev-parse", "main"]),
    );
    reader.git(["fsck", "--strict"]);
}
