//! Pushes to servers that have fewer abilities than git, or that fail. What stands
//! in for them is a program that runs in place of `ssh`.

use super::{MAIN, spec, statuses};
use crate::support::{Hooks, bare, environment, follower, open, origin, refs, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    PushOptions, PushReport, PushStatus, Rejection, RemoteError, RemoteResult, Session, push,
};
use pretty_assertions::assert_eq;
use std::{thread, time::Duration};

const TOPIC: &str = "refs/heads/topic";

/// Writes what the repository `$1` says before it takes commands.
const ADVERTISEMENT: &str = "git receive-pack --advertise-refs $1";

/// Receives a push to the repository `$1`, but calls `abilities` by names that
/// nobody knows. The length of the line has to stay the same.
fn without(abilities: &[&str]) -> String {
    let changes = abilities.iter().map(|ability| {
        let unknown = ability.to_uppercase();
        format!(" | sed 's/{ability}/{unknown}/'")
    });
    let changes = changes.collect::<String>();
    format!("{ADVERTISEMENT}{changes}; exec git receive-pack --stateless-rpc $1")
}

/// A repository with one commit, and a remote behind a program of the test.
struct Scene {
    local: Fixture,
    remote: Fixture,
    programs: Fixture,
}

impl Scene {
    fn new(script: &str) -> Self {
        let remote = bare();
        let programs = Fixture::empty_directory();
        let script = format!("set -- {}\n{script}", remote.path().display());
        Hooks::install(programs.path(), "ssh", &script);
        let local = follower(&format!("ssh://server{}", remote.path().display()));
        local.commit_file("file", "1", "one");
        Self {
            local,
            remote,
            programs,
        }
    }

    fn session(&self) -> Session {
        let program = self.programs.join("ssh").display().to_string();
        let variables = [("GIT_SSH", program), ("GIT_SSH_VARIANT", "ssh".to_owned())];
        Session {
            environment: environment(variables),
            ..session()
        }
    }

    fn try_push(&self, options: &PushOptions) -> RemoteResult<PushReport> {
        self.push_in(&self.session(), options)
    }

    fn push_in(&self, session: &Session, options: &PushOptions) -> RemoteResult<PushReport> {
        let specs = [spec(MAIN, MAIN), spec(MAIN, TOPIC)];
        push(&open(&self.local), &origin(), &specs, options, session)
    }

    fn push(&self) -> PushReport {
        self.try_push(&PushOptions::default()).expect("push")
    }

    fn error(&self, options: &PushOptions) -> String {
        let error = self.try_push(options).expect_err("the server fails");
        assert_eq!(refs(&self.remote), "");
        error.to_string()
    }
}

#[test]
fn a_server_without_bands_reports_what_it_did() {
    let scene = Scene::new(&without(&["side-band-64k"]));
    Hooks::install(
        &scene.remote.join("hooks"),
        "update",
        "test $1 = refs/heads/main",
    );
    let declined = PushStatus::Rejected(Rejection::Remote("hook declined".to_owned()));
    assert_eq!(statuses(&scene.push()), [PushStatus::Updated, declined]);
    let tip = scene.local.git(["rev-parse", "main"]);
    assert_eq!(refs(&scene.remote), format!("{MAIN} {tip}"));
}

#[test]
fn a_server_that_would_report_nothing_gets_nothing() {
    let scene = Scene::new(&without(&["report-status"]));
    assert_eq!(
        scene.error(&PushOptions::default()),
        "the server broke the protocol: it does not report what becomes of a push",
    );
}

#[test]
fn a_push_that_has_to_be_atomic_needs_a_server_that_can() {
    let scene = Scene::new(&without(&["atomic"]));
    let options = PushOptions {
        atomic: true,
        ..PushOptions::default()
    };
    assert_eq!(
        scene.error(&options),
        "the server broke the protocol: it cannot update either all refs or none",
    );
    assert_eq!(statuses(&scene.push()), [const { PushStatus::Updated }; 2]);
}

/// Writes a line in one of the bands that the answer of a server is divided into.
fn say(band: u8, text: &str) -> String {
    let length = text.len() + "0000".len() + 1;
    format!(r"printf '{length:04x}\00{band}{text}'")
}

#[test]
fn a_server_that_fails_is_quoted() {
    let too_large = say(2, "it is too large");
    let careful = say(2, "careful");
    let disk_full = say(3, "the disk is full");
    for (answer, expected) in [
        (
            format!("{careful}; {disk_full}"),
            "the server reported: careful\nthe disk is full",
        ),
        (
            too_large,
            "the server reported: it is too large\nthe server closed the connection unexpectedly",
        ),
        (
            format!("{}; cat > /dev/null", say(4, "?")),
            "the server broke the protocol: its answer is not divided into bands",
        ),
    ] {
        let scene = Scene::new(&format!("{ADVERTISEMENT}; {answer}"));
        assert_eq!(scene.error(&PushOptions::default()), expected);
    }
}

#[test]
fn a_talkative_server_is_cut_short() {
    const LIMIT: usize = 1 << 20;
    const NOTE: &str = "\nThe rest was left out because it is too long.\n";
    for (length, end) in [(LIMIT, ""), (LIMIT + 1, NOTE), (3 * LIMIT, NOTE)] {
        let scene = Scene::new("exec git receive-pack $1");
        Hooks::install(
            &scene.remote.join("hooks"),
            "pre-receive",
            &format!(r"head -c {length} /dev/zero | tr '\0' x >&2"),
        );
        let report = scene.push();
        assert_eq!(statuses(&report), [const { PushStatus::Updated }; 2]);
        let expected = format!("{}{end}", "x".repeat(LIMIT));
        assert!(report.messages == expected, "{}", report.messages.len());
    }
}

/// Two refs were pushed, so a server has little to report.
#[test]
fn a_report_without_an_end_is_an_error() {
    let endless = |line: &str| format!(r#"yes "$(printf '{line}')" | tr -d '\n'"#);
    let no_bands = without(&["side-band-64k"]);
    let (no_bands, _) = no_bands.split_once(';').expect("two commands");
    for (advertisement, line) in [(ADVERTISEMENT, r"0006\001x"), (no_bands, "0005x")] {
        let scene = Scene::new(&format!("{advertisement}; {}", endless(line)));
        assert_eq!(
            scene.error(&PushOptions::default()),
            "the server broke the protocol: its answer is too long",
        );
    }
}

/// What the server said before does not turn the cancellation into an error.
#[test]
fn a_push_is_cancelled_while_the_server_works() {
    let working = say(2, "working");
    let scene = Scene::new(&format!(
        "{ADVERTISEMENT}; {working}; touch $1/working; cat > /dev/null",
    ));
    let session = scene.session();
    let sign = scene.remote.join("working");
    let error = thread::scope(|scope| {
        scope.spawn(|| {
            while !sign.exists() {
                thread::sleep(Duration::from_millis(10));
            }
            thread::sleep(Duration::from_millis(100));
            session.cancel.cancel();
        });
        let report = scene.push_in(&session, &PushOptions::default());
        report.expect_err("cancelled")
    });
    assert!(matches!(error, RemoteError::Cancelled), "{error:?}");
}

#[test]
fn an_answer_that_is_not_divided_into_lines_is_an_error() {
    let scene = Scene::new(&format!("{ADVERTISEMENT}; printf oops; cat > /dev/null"));
    let error = scene.error(&PushOptions::default());
    assert!(
        error.starts_with("the server broke the protocol: "),
        "{error}",
    );
}

#[test]
fn a_ref_without_a_name_is_an_error() {
    let scene = Scene::new(&format!("{ADVERTISEMENT} | sed 's/0000000/abcdefg/'"));
    let zeros = "0".repeat(33);
    let expected = format!(
        "the server broke the protocol: “abcdefg{zeros} capabilities^{{}}” does not name a ref",
    );
    assert_eq!(scene.error(&PushOptions::default()), expected);
}

#[test]
fn object_ids_of_another_kind_are_an_error() {
    let scene = Scene::new("exec git receive-pack $1");
    scene.local.git(["init", "--quiet"]);
    let path = scene.remote.join("other.git");
    let path = path.to_str().expect("a temporary path");
    scene
        .remote
        .git(["init", "-q", "--bare", "--object-format=sha256", path]);
    Hooks::install(
        scene.programs.path(),
        "ssh",
        &format!("exec git receive-pack {path}"),
    );
    assert_eq!(
        scene.error(&PushOptions::default()),
        "the server broke the protocol: it has sha256 object ids, and this repository has sha1 ones",
    );
}

/// The server tells which commits the other repository has, so that they are not
/// sent once more.
#[test]
fn what_the_remote_borrows_from_another_repository_is_not_sent() {
    let scene = Scene::new("exec git receive-pack $1");
    let lender = scene.remote.join("lender.git");
    let lender = lender.to_str().expect("a temporary path");
    scene.local.git(["clone", "--quiet", "--bare", ".", lender]);
    scene
        .remote
        .write("objects/info/alternates", format!("{lender}/objects\n"));
    scene.local.commit_file("file", "2", "two");
    assert_eq!(statuses(&scene.push()), [const { PushStatus::Updated }; 2]);
    let count = scene.remote.git(["count-objects", "-v"]);
    assert!(count.contains("count: 3\n"), "{count}");
}
