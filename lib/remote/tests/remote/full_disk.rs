//! What a full disk leaves behind.
//!
//! A limit on the size of a file stands in for it, because a write above the limit
//! fails in the middle as it does on a full disk. Each test runs itself again under
//! the limit.

use crate::support::{bare, follower, noise, open, origin, program, push, ref_name, refs, session};
use command_extra::CommandExtra;
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    CloneOptions, FetchOptions, PushOptions, PushSource, PushSpec, PushStatus, Rejection,
    RemoteError, RemoteUrl, clone, fetch,
};
use std::{env, fs, path::Path};

/// How many blocks of 512 bytes a file may have.
const LIMIT: &str = "32";
/// What the system says of a write above the limit.
const FULL: &str = "os error 27";
const IS_LIMITED: &str = "GITGRS_TEST_IS_LIMITED";

/// Run `test`, which has this name, under the limit.
fn under_the_limit(name: &str, test: fn()) {
    if env::var_os(IS_LIMITED).is_some() {
        return test();
    }
    // Without the trap, the signal that announces the limit ends the program.
    let script = r#"trap "" XFSZ; ulimit -f "$1"; shift; exec "$@""#;
    let tests = env::current_exe().expect("the path of this program");
    let output = program("sh")
        .with_args(["-c", script, "sh", LIMIT])
        .with_arg(tests)
        .with_args(["--exact", name])
        .with_env(IS_LIMITED, "")
        // A profile of the coverage may be larger than the limit.
        .with_env("LLVM_PROFILE_FILE", "/dev/null")
        .output()
        .expect("run the test");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("1 passed"), "{text}");
}

/// A repository whose pack is above the limit, and no file of which is.
fn with_large_pack() -> Fixture {
    let source = Fixture::new();
    for part in noise(48_000).chunks(12_000) {
        source.commit_file("file", part, "another part");
    }
    source
}

fn url(fixture: &Fixture) -> &str {
    fixture.path().to_str().expect("a temporary path")
}

fn is_empty(directory: &Path) -> bool {
    let mut entries = fs::read_dir(directory).expect("read the directory");
    entries.next().is_none()
}

fn assert_clone_leaves_nothing(source: &Fixture) {
    let parent = Fixture::empty_directory();
    let url = RemoteUrl::parse(url(source)).expect("a URL");
    let destination = parent.join("outer/inner");
    let error = clone(&url, &destination, CloneOptions::default(), &session());
    let error = error.expect_err("the disk is full").to_string();
    assert!(error.contains(FULL), "{error}");
    assert!(is_empty(parent.path()));
}

#[test]
fn a_clone_whose_pack_does_not_fit_leaves_nothing() {
    under_the_limit(
        "full_disk::a_clone_whose_pack_does_not_fit_leaves_nothing",
        || assert_clone_leaves_nothing(&with_large_pack()),
    );
}

#[test]
fn a_clone_whose_files_do_not_fit_leaves_nothing() {
    under_the_limit(
        "full_disk::a_clone_whose_files_do_not_fit_leaves_nothing",
        || {
            let source = Fixture::new();
            let script = "head -c 100000 /dev/zero | git hash-object -w --stdin";
            let output = program("sh")
                .with_args(["-c", script])
                .with_current_dir(source.path())
                .output()
                .expect("run git");
            let id = String::from_utf8(output.stdout).expect("plain text");
            let entry = format!("100644,{},zeros", id.trim());
            source.git(["update-index", "--add", "--cacheinfo", &entry]);
            source.git(["commit", "--quiet", "-m", "zeros"]);
            assert_clone_leaves_nothing(&source);
        },
    );
}

#[test]
fn a_fetch_whose_pack_does_not_fit_leaves_the_repository_as_it_was() {
    under_the_limit(
        "full_disk::a_fetch_whose_pack_does_not_fit_leaves_the_repository_as_it_was",
        || {
            let source = with_large_pack();
            let follower = follower(url(&source));
            let options = FetchOptions::default();
            let error = fetch(&open(&follower), &origin(), options, &session());
            let error = error.expect_err("the disk is full").to_string();
            assert!(error.contains(FULL), "{error}");
            assert_eq!(refs(&follower), "");
            assert!(is_empty(&follower.join(".git/objects/pack")));
        },
    );
}

#[test]
fn a_push_whose_pack_does_not_fit_is_refused() {
    under_the_limit(
        "full_disk::a_push_whose_pack_does_not_fit_is_refused",
        || {
            let remote = bare();
            let local = with_large_pack();
            local.git(["remote", "add", "origin", url(&remote)]);
            let main = ref_name("refs/heads/main");
            let spec = PushSpec {
                source: Some(PushSource::Ref(main.clone())),
                destination: main,
                force: false,
                expected: None,
            };
            let options = PushOptions::default();
            let report = push(&open(&local), &origin(), &[spec], &options, &session());
            let report = report.expect("push");
            let [pushed] = report.refs.as_slice() else {
                panic!("one ref was pushed: {report:?}");
            };
            assert!(
                matches!(
                    &pushed.status,
                    PushStatus::Rejected(Rejection::Remote(reason)) if reason.contains(FULL),
                ),
                "{pushed:?}",
            );
            assert_eq!(refs(&remote), "");
            assert!(is_empty(&remote.join("objects/pack")));
        },
    );
}

/// Each line of the record stands for itself, so nothing shows that others are
/// missing.
#[test]
fn a_record_that_does_not_fit_is_left_out_as_a_whole() {
    under_the_limit(
        "full_disk::a_record_that_does_not_fit_is_left_out_as_a_whole",
        || {
            let source = Fixture::new();
            let id = source.commit_file("file", "1", "one");
            let script = r#"
                for number in $(seq 100); do
                    echo "create refs/heads/$1-$number $2"
                done | git update-ref --stdin
            "#;
            let output = program("sh")
                .with_args(["-c", script, "sh", &"x".repeat(200), &id])
                .with_current_dir(source.path())
                .output()
                .expect("run git");
            assert!(output.status.success(), "{output:?}");
            let follower = follower(url(&source));
            let options = FetchOptions::default();
            let error = fetch(&open(&follower), &origin(), options, &session());
            let error = error.expect_err("the disk is full");
            assert!(
                matches!(&error, RemoteError::File { path, .. } if path.ends_with("FETCH_HEAD")),
                "{error:?}",
            );
            assert_eq!(follower.read(".git/FETCH_HEAD").len(), 0);
            assert_eq!(refs(&follower).lines().count(), 101);
        },
    );
}
