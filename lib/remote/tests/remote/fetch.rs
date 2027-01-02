mod local;
mod obstacles;
mod record;
mod tags;
mod unreadable;

use crate::support::{follower, kept_packs, open, origin, refs, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    FetchOptions, FetchRejection, FetchReport, RefUpdateKind, RemoteError, TagPolicy, fetch,
};
use pretty_assertions::assert_eq;

fn url(fixture: &Fixture) -> String {
    fixture
        .path()
        .to_str()
        .expect("a temporary path")
        .to_owned()
}

fn fetch_into(fixture: &Fixture, options: FetchOptions) -> FetchReport {
    fetch(&open(fixture), &origin(), options, &session()).expect("fetch")
}

/// The names and kinds of what a fetch reported.
fn changes(report: &FetchReport) -> Vec<(String, RefUpdateKind)> {
    report
        .updates
        .iter()
        .map(|update| (update.name.to_string(), update.kind.clone()))
        .collect()
}

/// A twin of `fixture` that git fetched into.
fn fetched_by_git(source: &Fixture, arguments: &[&str]) -> Fixture {
    let twin = follower(&url(source));
    twin.git([&["fetch", "--quiet"], arguments].concat());
    twin
}

#[test]
fn a_first_fetch_brings_every_branch_and_the_tags_on_them() {
    let source = Fixture::new();
    source.commit_file("dir/one", "1", "one");
    source.git(["tag", "-a", "-m", "annotated", "v1"]);
    source.git(["tag", "light"]);
    source.git(["checkout", "-q", "-b", "side"]);
    source.commit_file("dir/two", "2", "two");
    let follower = follower(&url(&source));
    let report = fetch_into(&follower, FetchOptions::default());
    assert_eq!(
        changes(&report),
        [
            ("refs/remotes/origin/main".to_owned(), RefUpdateKind::New),
            ("refs/remotes/origin/side".to_owned(), RefUpdateKind::New),
            ("refs/tags/light".to_owned(), RefUpdateKind::New),
            ("refs/tags/v1".to_owned(), RefUpdateKind::New),
        ],
    );
    let twin = fetched_by_git(&source, &[]);
    assert_eq!(refs(&follower), refs(&twin));
    assert_eq!(
        follower.read(".git/FETCH_HEAD"),
        twin.read(".git/FETCH_HEAD"),
    );
    follower.git(["fsck", "--strict"]);
}

/// Two followers that fetched from `source`, one of which git fetches into and
/// the other one this crate.
struct Pair {
    ours: Fixture,
    theirs: Fixture,
}

impl Pair {
    fn of(source: &Fixture) -> Self {
        let pair = Self {
            ours: follower(&url(source)),
            theirs: follower(&url(source)),
        };
        pair.fetch(FetchOptions::default(), &[]);
        pair
    }

    fn git(&self, arguments: &[&str]) {
        self.ours.git(arguments);
        self.theirs.git(arguments);
    }

    /// Fetch both ways, and compare the refs that this leaves.
    fn fetch(&self, options: FetchOptions, arguments: &[&str]) -> FetchReport {
        let report = fetch_into(&self.ours, options);
        // git fails when it rejects one of the refs.
        self.theirs.try_git_in(
            self.theirs.path(),
            [&["fetch", "--quiet"], arguments].concat(),
        );
        assert_eq!(refs(&self.ours), refs(&self.theirs));
        assert_eq!(
            self.ours.git(["rev-list", "--all", "--objects"]),
            self.theirs.git(["rev-list", "--all", "--objects"]),
        );
        self.ours.git(["fsck", "--strict"]);
        assert_eq!(kept_packs(&self.ours.join(".git")), 0);
        report
    }
}

#[test]
fn a_second_fetch_moves_what_moved_and_says_from_where() {
    let source = Fixture::new();
    let old = source.commit_file("file", "1", "one");
    let pair = Pair::of(&source);
    assert_eq!(pair.fetch(FetchOptions::default(), &[]).updates, []);
    let new = source.commit_file("file", "2", "two");
    let report = pair.fetch(FetchOptions::default(), &[]);
    let [update] = report.updates.as_slice() else {
        panic!("one ref changed: {report:?}");
    };
    assert_eq!(update.kind, RefUpdateKind::FastForward);
    assert_eq!(update.old.map(|id| id.to_string()), Some(old));
    assert_eq!(update.new.map(|id| id.to_string()), Some(new));
    assert_eq!(
        pair.ours
            .git(["reflog", "-1", "--format=%gs", "refs/remotes/origin/main"]),
        "fetch: origin",
    );
}

/// The repository has more commits of its own than the first question to the
/// server names.
#[test]
fn what_is_known_is_found_below_many_commits_of_ones_own() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let pair = Pair::of(&source);
    pair.fetch(FetchOptions::default(), &[]);
    pair.git(&["reset", "--quiet", "--hard", "origin/main"]);
    for _ in 0..40 {
        pair.git(&["commit", "--quiet", "--allow-empty", "-m", "own"]);
    }
    source.commit_file("file", "2", "two");
    pair.fetch(FetchOptions::default(), &[]);
    pair.ours.git(["fsck", "--strict"]);
}

/// The clock of whoever makes a commit can be slow.
#[test]
fn a_commit_that_claims_to_be_older_than_its_parent_rewrites_nothing() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let commit = source.git(["cat-file", "commit", "HEAD"]);
    let (commit, _) = commit.split_once("\ncommitter ").expect("a committer");
    let commit = format!("{commit}\ncommitter Ada <ada@example.com> 4000000000 +0000\n\none\n");
    source.write("commit", commit);
    let commit = source.git(["hash-object", "-t", "commit", "-w", "commit"]);
    source.git(["reset", "-q", "--hard", &commit]);
    let pair = Pair::of(&source);
    let moved = |refspec: &str| {
        pair.git(&["config", "remote.origin.fetch", refspec]);
        source.commit_file("file", refspec, "earlier");
        changes(&pair.fetch(FetchOptions::default(), &[]))
    };
    let expected = [(
        "refs/remotes/origin/main".to_owned(),
        RefUpdateKind::FastForward,
    )];
    assert_eq!(moved("+refs/heads/*:refs/remotes/origin/*"), expected);
    pair.git(&["update-ref", "refs/remotes/origin/main", &commit]);
    assert_eq!(moved("refs/heads/*:refs/remotes/origin/*"), expected);
}

#[test]
fn a_rewritten_branch_is_forced_or_rejected_as_its_refspec_says() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let pair = Pair::of(&source);
    source.git(["commit", "-q", "--amend", "-m", "another"]);
    let report = pair.fetch(FetchOptions::default(), &[]);
    assert_eq!(
        changes(&report),
        [("refs/remotes/origin/main".to_owned(), RefUpdateKind::Forced)],
    );
    pair.git(&[
        "config",
        "remote.origin.fetch",
        "refs/heads/*:refs/remotes/origin/*",
    ]);
    source.git(["commit", "-q", "--amend", "-m", "a third"]);
    let report = pair.fetch(FetchOptions::default(), &[]);
    assert_eq!(
        changes(&report),
        [(
            "refs/remotes/origin/main".to_owned(),
            RefUpdateKind::Rejected(FetchRejection::LosesCommits)
        )],
    );
}

#[test]
fn pruning_deletes_what_is_gone_and_makes_room_for_what_is_new() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["branch", "topic"]);
    let pair = Pair::of(&source);
    pair.git(&["remote", "set-head", "origin", "main"]);
    pair.git(&["update-ref", "refs/remotes/other/topic", "origin/topic"]);
    source.git(["branch", "-D", "topic"]);
    let keep = pair.fetch(FetchOptions::default(), &[]);
    assert_eq!(keep.updates, []);
    source.git(["branch", "topic/below"]);
    let options = FetchOptions {
        prune: true,
        ..FetchOptions::default()
    };
    let report = pair.fetch(options, &["--prune"]);
    assert_eq!(
        changes(&report),
        [
            (
                "refs/remotes/origin/topic".to_owned(),
                RefUpdateKind::Deleted
            ),
            (
                "refs/remotes/origin/topic/below".to_owned(),
                RefUpdateKind::New
            ),
        ],
    );
}

#[test]
fn the_configuration_can_ask_for_pruning() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["branch", "topic"]);
    let pair = Pair::of(&source);
    source.git(["branch", "-D", "topic"]);
    pair.git(&["config", "fetch.prune", "true"]);
    pair.git(&["config", "remote.origin.prune", "false"]);
    assert_eq!(pair.fetch(FetchOptions::default(), &[]).updates, []);
    pair.git(&["config", "--unset", "remote.origin.prune"]);
    assert_eq!(
        changes(&pair.fetch(FetchOptions::default(), &[])),
        [(
            "refs/remotes/origin/topic".to_owned(),
            RefUpdateKind::Deleted
        )],
    );
}

#[test]
fn the_tag_policy_decides_which_tags_come_along() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["tag", "-a", "-m", "on the branch", "reachable"]);
    source.git(["checkout", "-q", "--detach"]);
    source.commit_file("file", "2", "two");
    source.git(["tag", "-a", "-m", "beside it", "unreachable"]);
    source.git(["checkout", "-q", "main"]);
    let tags = |policy, argument: &[&str]| {
        let pair = Pair {
            ours: follower(&url(&source)),
            theirs: follower(&url(&source)),
        };
        let options = FetchOptions {
            tags: policy,
            ..FetchOptions::default()
        };
        pair.fetch(options, argument);
        pair.ours.git(["tag", "--list"])
    };
    assert_eq!(tags(TagPolicy::Automatic, &[]), "reachable");
    assert_eq!(tags(TagPolicy::None, &["--no-tags"]), "");
    assert_eq!(tags(TagPolicy::All, &["--tags"]), "reachable\nunreachable");
}

/// The server sends no object for such a fetch, apart from the tag itself.
#[test]
fn a_tag_that_was_added_to_a_known_commit_comes_along() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let pair = Pair::of(&source);
    source.git(["tag", "-a", "-m", "annotated", "late"]);
    source.git(["tag", "late-and-light"]);
    let report = pair.fetch(FetchOptions::default(), &[]);
    assert_eq!(
        changes(&report),
        [
            ("refs/tags/late-and-light".to_owned(), RefUpdateKind::New),
            ("refs/tags/late".to_owned(), RefUpdateKind::New),
        ],
    );
}

#[test]
fn a_moved_tag_is_kept_and_reported_only_when_all_tags_were_asked_for() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["tag", "v1"]);
    let pair = Pair::of(&source);
    source.commit_file("file", "2", "two");
    source.git(["tag", "-f", "v1"]);
    let report = pair.fetch(FetchOptions::default(), &[]);
    assert_eq!(
        changes(&report),
        [(
            "refs/remotes/origin/main".to_owned(),
            RefUpdateKind::FastForward
        )],
    );
    let options = FetchOptions {
        tags: TagPolicy::All,
        ..FetchOptions::default()
    };
    assert_eq!(
        changes(&pair.fetch(options, &["--tags"])),
        [(
            "refs/tags/v1".to_owned(),
            RefUpdateKind::Rejected(FetchRejection::TagExists)
        )],
    );
}

#[test]
fn an_empty_repository_has_nothing_to_fetch() {
    let source = Fixture::new();
    let follower = follower(&url(&source));
    assert_eq!(fetch_into(&follower, FetchOptions::default()).updates, []);
}

#[test]
fn a_shallow_source_gives_its_boundary_along() {
    let whole = Fixture::new();
    whole.commit_file("file", "1", "one");
    let tip = whole.commit_file("file", "2", "two");
    let source = Fixture::empty_directory();
    source.git([
        "clone",
        "-q",
        "--depth=1",
        &format!("file://{}", url(&whole)),
        ".",
    ]);
    let follower = follower(&url(&source));
    fetch_into(&follower, FetchOptions::default());
    assert_eq!(follower.git(["rev-list", "--all"]), tip);
    assert_eq!(follower.read(".git/shallow"), format!("{tip}\n").as_bytes());
}

/// A shallow repository has the commits that its refs point at, and not what is
/// before them.
#[test]
fn a_shallow_repository_gets_the_history_that_another_branch_needs() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["branch", "other"]);
    source.commit_file("file", "2", "two");
    let clones = Fixture::empty_directory();
    let address = format!("file://{}", url(&source));
    let depth = [
        "clone",
        "--quiet",
        "--depth=1",
        "--branch=main",
        &address,
        ".",
    ];
    clones.git(depth);
    let every_branch = "+refs/heads/*:refs/remotes/origin/*";
    clones.git(["config", "remote.origin.fetch", every_branch]);
    fetch_into(&clones, FetchOptions::default());
    assert_eq!(clones.git(["log", "--format=%s", "origin/other"]), "one");
    assert_eq!(clones.git(["show", "origin/other:file"]), "1");
    clones.git(["fsck", "--strict"]);
}

#[test]
fn object_ids_of_another_kind_are_an_error() {
    let source = Fixture::empty_directory();
    source.git(["init", "-q", "--object-format=sha256"]);
    source.git(["config", "user.name", "A U Thor"]);
    source.git(["config", "user.email", "author@example.com"]);
    source.commit_file("file", "1", "one");
    let follower = follower(&url(&source));
    let error = fetch(
        &open(&follower),
        &origin(),
        FetchOptions::default(),
        &session(),
    )
    .expect_err("the formats differ");
    assert!(error.to_string().contains("sha256"), "{error}");
}

#[test]
fn a_url_is_rewritten_by_the_longest_prefix_that_matches() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let follower = follower("short:long/repository");
    follower.git(["config", "url./nowhere/.insteadOf", "short:"]);
    follower.git([
        "config",
        &format!("url.{}.insteadOf", url(&source)),
        "short:long/repository",
    ]);
    let report = fetch_into(&follower, FetchOptions::default());
    assert_eq!(report.remote_url.to_string(), url(&source));
    assert_eq!(report.updates.len(), 1);
}

#[test]
fn what_cannot_be_fetched_from_is_named() {
    let fail = |follower: &Fixture, remote: &str| {
        let remote = gitgrs_git::RemoteName::new(remote).expect("a valid name");
        fetch(
            &open(follower),
            &remote,
            FetchOptions::default(),
            &session(),
        )
        .expect_err("there is nothing to fetch from")
    };
    let missing = follower("/nowhere/at all");
    assert!(matches!(
        fail(&missing, "upstream"),
        RemoteError::UnknownRemote { name } if name.as_bstr() == "upstream",
    ));
    assert!(matches!(
        fail(&missing, "origin"),
        RemoteError::RepositoryNotFound { url } if url == "/nowhere/at all",
    ));
    let helper = follower("ext::sh -c true");
    assert!(matches!(
        fail(&helper, "origin"),
        RemoteError::UnsupportedScheme { .. },
    ));
    let broken = fail(&follower("https://user:secret@host:port/"), "origin");
    assert!(broken.to_string().contains("host:port"), "{broken}");
    assert!(
        !format!("{broken} {broken:?}").contains("secret"),
        "{broken:?}",
    );
    missing.git(["config", "protocol.allow", "never"]);
    assert!(matches!(
        fail(&missing, "origin"),
        RemoteError::ForbiddenScheme { scheme, .. } if scheme == "file",
    ));
}

#[test]
fn a_cancelled_session_fetches_nothing() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let follower = follower(&url(&source));
    let session = session();
    session.cancel.cancel();
    let outcome = fetch(
        &open(&follower),
        &origin(),
        FetchOptions::default(),
        &session,
    );
    assert!(matches!(outcome, Err(RemoteError::Cancelled)));
    assert_eq!(refs(&follower), "");
}

#[test]
fn a_fetch_that_cannot_move_a_ref_leaves_no_keep_file() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let follower = follower(&url(&source));
    follower.write(".git/refs/remotes/origin/main.lock", "");
    let options = FetchOptions::default();
    fetch(&open(&follower), &origin(), options, &session()).expect_err("the ref is locked");
    assert_eq!(refs(&follower), "");
    assert_eq!(kept_packs(&follower.join(".git")), 0);
}

#[test]
fn a_branch_that_is_checked_out_stays_and_the_reason_is_told() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let pair = Pair::of(&source);
    pair.git(&["reset", "--quiet", "--hard", "origin/main"]);
    pair.git(&["config", "remote.origin.fetch", "refs/heads/*:refs/heads/*"]);
    assert_eq!(pair.fetch(FetchOptions::default(), &[]).updates, []);
    source.commit_file("file", "2", "two");
    assert_eq!(
        changes(&pair.fetch(FetchOptions::default(), &[])),
        [(
            "refs/heads/main".to_owned(),
            RefUpdateKind::Rejected(FetchRejection::CheckedOut),
        )],
    );
}
