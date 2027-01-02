use crate::{
    BranchName, CommitId, Divergence, GitError, Head, Message, OtherTarget, Ref, RefName,
    RefSnapshot, RemoteName, Repository,
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::str::FromStr;

fn id(hex: &str) -> CommitId {
    gix::ObjectId::from_str(hex).expect("an id").into()
}

fn refs(fixture: &Fixture) -> RefSnapshot {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    repository.refs().expect("read the refs")
}

fn names(snapshot: &RefSnapshot) -> Vec<String> {
    snapshot
        .refs
        .iter()
        .map(|found| found.name.to_string())
        .collect()
}

fn find(snapshot: &RefSnapshot, name: &str) -> Ref {
    let mut refs = snapshot.refs.iter();
    let found = refs.find(|found| found.name.to_string() == name);
    found.expect("the ref is listed").clone()
}

fn main() -> BranchName {
    BranchName::new("main").expect("a valid name")
}

#[test]
fn a_remote_has_a_main_branch() {
    let fixture = Fixture::new();
    fixture.commit("first");
    fixture.git(["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let main = "refs/remotes/origin/main";
    fixture.git(["symbolic-ref", "refs/remotes/origin/HEAD", main]);
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let head = |remote: &str| repository.remote_head(remote.into());
    assert_eq!(
        head("origin").map(|name| name.to_string()),
        Some(main.to_owned()),
    );
    for remote in ["other", "..", "", "a b"] {
        assert_eq!(head(remote), None, "{remote}");
    }
}

#[test]
fn every_kind_of_ref_is_listed() {
    let fixture = Fixture::new();
    let first = id(&fixture.commit("first"));
    fixture.git(["tag", "light"]);
    fixture.git(["update-ref", "refs/remotes/origin/main", "HEAD"]);
    fixture.git([
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ]);
    fixture.git(["update-ref", "refs/pull/1/head", "HEAD"]);
    fixture.git(["pack-refs", "--all"]);
    fixture.git(["branch", "loose"]);
    let snapshot = refs(&fixture);
    let expected = [
        "refs/heads/loose",
        "refs/heads/main",
        "refs/pull/1/head",
        "refs/remotes/origin/main",
        "refs/tags/light",
    ];
    assert_eq!(names(&snapshot), expected);
    assert!(
        snapshot
            .refs
            .iter()
            .all(|found| found.commit == first && found.tag.is_none()),
    );
    assert_eq!(
        snapshot.head,
        Head::Branch {
            name: main(),
            commit: first
        },
    );
}

#[test]
fn a_ref_that_leads_to_no_commit_says_what_it_leads_to() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "content", "first");
    fixture.git(["tag", "blob", "HEAD:file"]);
    fixture.git(["tag", "--annotate", "tree", "-m", "x", "HEAD^{tree}"]);
    let missing = "0123456789012345678901234567890123456789";
    fixture.write(".git/refs/heads/broken", format!("{missing}\n"));
    let file = fixture.git(["rev-parse", "HEAD:file"]);
    fixture.write(".git/refs/heads/file", format!("{file}\n"));
    let snapshot = refs(&fixture);
    assert_eq!(names(&snapshot), ["refs/heads/main"]);
    let others = snapshot.others.iter().map(|other| {
        let target = match &other.target {
            OtherTarget::File(id) => format!("file {id}"),
            OtherTarget::Directory(id) => format!("directory {id}"),
            OtherTarget::Broken(reason) | OtherTarget::Damaged(reason) => reason.clone(),
        };
        (other.name.to_string(), target)
    });
    let others: Vec<_> = others.collect();
    let tree = fixture.git(["rev-parse", "HEAD^{tree}"]);
    let expected = [
        ("refs/heads/broken", others[0].1.clone()),
        ("refs/heads/file", format!("{file} is a blob and no commit")),
        ("refs/tags/blob", format!("file {file}")),
        ("refs/tags/tree", format!("directory {tree}")),
    ];
    let expected = expected.map(|(name, target)| (name.to_owned(), target));
    assert_eq!(others, expected);
    assert!(others[0].1.contains(missing), "{}", others[0].1);
}

#[test]
fn an_annotated_tag_leads_to_its_commit() {
    let fixture = Fixture::new();
    let first = id(&fixture.commit("first"));
    fixture.git(["tag", "--annotate", "v1", "-m", "Release\n\nNotes"]);
    fixture.git(["tag", "--annotate", "nested", "-m", "x", "v1"]);
    let snapshot = refs(&fixture);
    let tag = find(&snapshot, "refs/tags/v1");
    assert_eq!(tag.commit, first);
    assert_eq!(find(&snapshot, "refs/tags/nested").commit, first);
    let tag = tag.tag.expect("it has an object of its own");
    assert_eq!(tag.to_string(), fixture.git(["rev-parse", "v1"]));
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let tag = repository.tag(tag).expect("read the tag");
    let message = Message {
        subject: "Release".to_owned(),
        body: "Notes".to_owned(),
    };
    assert_eq!(tag.message, message);
    assert_eq!(tag.tagger.expect("git wrote one").identity.name, "A U Thor");
}

#[test]
fn the_last_activity_of_a_tag_is_when_it_was_tagged() {
    let fixture = Fixture::new();
    fixture.commit("first");
    fixture.git(["tag", "light"]);
    fixture.git(["tag", "--annotate", "old", "-m", "x"]);
    fixture.commit("second");
    fixture.git(["tag", "--annotate", "new", "-m", "x", "HEAD~1"]);
    let snapshot = refs(&fixture);
    let activity = |name| find(&snapshot, name).last_activity.expect("it has a date");
    assert_eq!(activity("refs/tags/light"), activity("refs/tags/old"));
    assert_eq!(activity("refs/tags/new"), activity("refs/heads/main"));
    assert!(activity("refs/tags/old") < activity("refs/tags/new"));
}

#[test]
fn a_branch_can_follow_another_local_one() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "one\n", "one");
    fixture.git(["branch", "--quiet", "--track", "topic", "main"]);
    let snapshot = refs(&fixture);
    let upstream = find(&snapshot, "refs/heads/topic").upstream;
    assert_eq!(
        upstream.expect("it is configured").to_string(),
        "refs/heads/main",
    );
}

#[test]
fn a_branch_knows_its_upstream_even_when_that_is_gone() {
    let fixture = Fixture::new();
    fixture.commit("first");
    fixture.git(["remote", "add", "origin", "https://example.com/project.git"]);
    fixture.git(["config", "branch.main.remote", "origin"]);
    fixture.git(["config", "branch.main.merge", "refs/heads/trunk"]);
    let snapshot = refs(&fixture);
    let upstream = find(&snapshot, "refs/heads/main").upstream;
    let upstream = upstream.expect("it is configured").to_string();
    assert_eq!(upstream, "refs/remotes/origin/trunk");
    assert_eq!(
        snapshot.remotes,
        [RemoteName::new("origin").expect("a valid name")],
    );
}

#[test]
fn head_says_what_is_checked_out() {
    let fixture = Fixture::new();
    assert_eq!(refs(&fixture).head, Head::Unborn(Some(main())));
    let first = id(&fixture.commit("first"));
    fixture.git(["switch", "--quiet", "--detach"]);
    let head = refs(&fixture).head;
    assert_eq!(head, Head::Detached(first));
    let repository = Repository::open(fixture.path()).expect("open the repository");
    assert_eq!(repository.head(), head);
    assert_eq!((head.commit(), head.branch()), (Some(first), None));
}

#[test]
fn head_gives_the_branch_and_the_commit_it_has() {
    let commit = id("0123456789012345678901234567890123456789");
    let born = Head::Branch {
        name: main(),
        commit,
    };
    assert_eq!(
        (born.commit(), born.branch()),
        (Some(commit), Some(&main())),
    );
    let unborn = Head::Unborn(Some(main()));
    assert_eq!((unborn.commit(), unborn.branch()), (None, Some(&main())));
    assert_eq!(
        (Head::Unreadable.commit(), Head::Unreadable.branch()),
        (None, None),
    );
}

#[test]
fn stashes_are_listed_from_the_newest() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "first");
    for content in ["2", "3"] {
        fixture.write("file", content);
        fixture.git(["stash", "push", "--quiet", "-m", content]);
    }
    let snapshot = refs(&fixture);
    let stashes = snapshot.stashes.iter();
    let stashes: Vec<_> = stashes
        .map(|stash| {
            (
                stash.index,
                stash.commit.to_string(),
                stash.message.as_str(),
            )
        })
        .collect();
    let commit = |name: &str| fixture.git(["rev-parse", name]);
    let expected = [
        (0, commit("stash@{0}"), "On main: 3"),
        (1, commit("stash@{1}"), "On main: 2"),
    ];
    assert_eq!(stashes, expected);
    assert_eq!(names(&snapshot), ["refs/heads/main"]);
}

#[test]
fn the_divergence_counts_what_only_one_side_has() {
    let fixture = Fixture::new();
    let base = id(&fixture.commit("base"));
    fixture.commit("ours 1");
    let ours = id(&fixture.commit("ours 2"));
    fixture.git(["switch", "--quiet", "--create", "theirs", "HEAD~2"]);
    let theirs = id(&fixture.commit("theirs"));
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let diverge = |left, right| {
        repository
            .divergence(left, right, &Cancel::default())
            .expect("count")
    };
    assert_eq!(
        diverge(ours, theirs),
        Divergence {
            ahead: 2,
            behind: 1
        },
    );
    assert_eq!(
        diverge(base, theirs),
        Divergence {
            ahead: 0,
            behind: 1
        },
    );
    assert_eq!(diverge(base, base), Divergence::default());
    let cancel = Cancel::default();
    cancel.cancel();
    let cancelled = repository.divergence(ours, theirs, &cancel);
    assert!(matches!(cancelled, Err(GitError::Cancelled)));
}

/// Compare what the two branches of a clone have for themselves with what git counts.
fn check_divergence(clone: &Fixture, name: &str) {
    let commit = |name| id(&clone.git(["rev-parse", name]));
    let repository = Repository::open(clone.path()).expect("open the clone");
    let [ours, theirs] = ["origin/main", "origin/theirs"].map(commit);
    let found = repository.divergence(ours, theirs, &Cancel::default());
    let Divergence { ahead, behind } = found.expect("count");
    let range = "origin/main...origin/theirs";
    let counted = clone.git(["rev-list", "--left-right", "--count", range]);
    assert_eq!(format!("{ahead}\t{behind}"), counted, "{name}");
}

#[test]
fn the_divergence_in_a_shallow_clone_is_that_of_git() {
    let source = Fixture::new();
    source.commit("first");
    source.commit("base");
    source.commit("ours 1");
    source.commit("ours 2");
    source.git(["switch", "--quiet", "--create", "theirs", "HEAD~2"]);
    source.commit("theirs");
    let address = format!("file://{}", source.path().display());
    for depth in ["1", "2", "3", "4"] {
        let [cut, shortened] = [Fixture::empty_directory(), Fixture::empty_directory()];
        let depth = format!("--depth={depth}");
        cut.git([
            "clone",
            "--quiet",
            "--no-single-branch",
            &depth,
            &address,
            ".",
        ]);
        // This one still has the commits that are beyond the end of its history.
        shortened.git(["clone", "--quiet", &address, "."]);
        shortened.git(["fetch", "--quiet", &depth]);
        for clone in [cut, shortened] {
            check_divergence(&clone, &depth);
        }
    }
}

/// A crash can leave such a file behind.
#[test]
fn a_ref_with_a_damaged_file_is_not_forgotten() {
    let fixture = Fixture::new();
    fixture.commit("first");
    fixture.git(["branch", "packed"]);
    fixture.git(["pack-refs", "--all"]);
    for name in ["empty", "a/b", "packed"] {
        fixture.write(format!(".git/refs/heads/{name}"), "");
    }
    let snapshot = refs(&fixture);
    let others = snapshot.others.iter().map(|other| {
        assert!(matches!(other.target, OtherTarget::Damaged(_)), "{other:?}");
        other.name.to_string()
    });
    let expected = ["refs/heads/a/b", "refs/heads/empty", "refs/heads/packed"];
    assert_eq!(others.collect::<Vec<_>>(), expected);
    assert_eq!(names(&snapshot), ["refs/heads/main"]);
}

#[test]
fn a_ref_belongs_to_the_remote_with_the_longest_name() {
    let fixture = Fixture::new();
    for remote in ["team", "team-2", "team/fork", "z"] {
        fixture.git(["config", &format!("remote.{remote}.url"), "/nowhere"]);
    }
    let snapshot = refs(&fixture);
    for (name, expected) in [
        ("refs/remotes/team/main", Some(("team", "main"))),
        ("refs/remotes/team/a/b", Some(("team", "a/b"))),
        ("refs/remotes/team/fork/topic", Some(("team/fork", "topic"))),
        ("refs/remotes/team/fork", Some(("team", "fork"))),
        ("refs/remotes/team-2/a", Some(("team-2", "a"))),
        ("refs/remotes/tea/m", None),
        ("refs/remotes/z", None),
        ("refs/heads/team/main", None),
    ] {
        let name = RefName::new(name).expect("a valid name");
        let split = snapshot.split_remote(&name);
        let split = split.map(|(remote, rest)| (remote.to_string(), rest.to_string()));
        let expected = expected.map(|(remote, rest)| (remote.to_owned(), rest.to_owned()));
        assert_eq!(split, expected, "{name}");
    }
}
