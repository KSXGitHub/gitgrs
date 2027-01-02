use crate::{RefName, RefSnapshot, RemoteName, Repository};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// What a repository knows whose remotes have these fetch refspecs.
fn with_refspecs(refspecs: &[(&str, &str)]) -> RefSnapshot {
    let fixture = Fixture::new();
    for (remote, refspec) in refspecs {
        fixture.git(["config", &format!("remote.{remote}.url"), "/nowhere"]);
        let key = format!("remote.{remote}.fetch");
        fixture.git(["config", "--add", &key, refspec]);
    }
    let repository = Repository::open(fixture.path()).expect("open the repository");
    repository.refs().expect("read the refs")
}

fn name(name: &str) -> RefName {
    RefName::new(name).expect("a valid name")
}

/// The ref that is fetched to another one, or why it is not known.
fn origin(snapshot: &RefSnapshot, fetched: &str) -> Result<String, String> {
    let origin = snapshot.tracking.origin(&name(fetched));
    origin
        .map(|origin| origin.to_string())
        .map_err(|error| error.to_string())
}

#[test]
fn a_refspec_says_what_a_ref_is_called_on_the_remote() {
    let snapshot = with_refspecs(&[
        ("origin", "+refs/heads/team/*:refs/remotes/origin/*"),
        ("origin", "+refs/pull/*/head:refs/remotes/origin/pr/*"),
        ("up", "refs/heads/*:refs/remotes/other/*"),
        ("up", "refs/heads/one:refs/remotes/single"),
    ]);
    for (fetched, expected) in [
        ("origin/up/to", "refs/heads/team/up/to of origin"),
        ("other/main", "refs/heads/main of up"),
        ("single", "refs/heads/one of up"),
    ] {
        let origin = origin(&snapshot, &format!("refs/remotes/{fetched}"));
        assert_eq!(origin.as_deref(), Ok(expected));
    }
}

#[test]
fn an_origin_that_is_not_certain_is_an_error() {
    let snapshot = with_refspecs(&[
        ("team", "+refs/heads/*:refs/remotes/team/*"),
        ("team/fork", "+refs/heads/*:refs/remotes/team/fork/*"),
        ("short", "main:refs/remotes/short/main"),
        ("most", "+refs/heads/*:refs/remotes/most/*"),
        ("most", "^refs/heads/secret"),
    ]);
    for (fetched, expected) in [
        (
            "refs/remotes/team/fork/topic",
            "several refs are fetched to refs/remotes/team/fork/topic: \
             refs/heads/fork/topic of team, refs/heads/topic of team/fork",
        ),
        (
            "refs/remotes/short/main",
            "the refspec that fetches refs/remotes/short/main does not spell out the name of the \
             ref on the remote",
        ),
        (
            "refs/remotes/svn/trunk",
            "no remote is configured to fetch refs/remotes/svn/trunk",
        ),
        (
            "refs/remotes/most/secret",
            "no remote is configured to fetch refs/remotes/most/secret",
        ),
    ] {
        let origin = origin(&snapshot, fetched);
        assert_eq!(origin, Err(expected.to_owned()));
    }
}

#[test]
fn the_branches_of_a_remote_have_its_own_names() {
    let snapshot = with_refspecs(&[
        ("origin", "+refs/heads/team/*:refs/remotes/origin/*"),
        ("origin", "+refs/pull/*/head:refs/remotes/pull/*"),
    ]);
    let fetched = ["origin/one", "pull/2", "elsewhere/main", "origin/two"];
    let fetched = fetched.map(|short| name(&format!("refs/remotes/{short}")));
    let branches = |remote: &str| {
        let remote = RemoteName::new(remote).expect("a valid name");
        let branches = snapshot.tracking.branches(&remote, fetched.iter());
        let branches = branches.iter().map(ToString::to_string);
        branches.collect::<Vec<_>>()
    };
    assert_eq!(branches("origin"), ["team/one", "team/two"]);
    assert_eq!(branches("other"), [""; 0]);
}

/// The library reads none of these addresses, and git reads the first two.
#[test]
fn a_remote_has_branches_whatever_its_url() {
    for url in ["[git@host:22]:/repo", "[git@host:22]:repo", "https://"] {
        let fixture = Fixture::new();
        fixture.commit("one");
        fixture.git(["config", "remote.origin.url", url]);
        let refspec = "+refs/heads/*:refs/remotes/origin/*";
        fixture.git(["config", "remote.origin.fetch", refspec]);
        fixture.git(["update-ref", "refs/remotes/origin/main", "HEAD"]);
        fixture.git(["branch", "--quiet", "--set-upstream-to=origin/main"]);
        let repository = Repository::open(fixture.path()).expect("open the repository");
        let snapshot = repository.refs().expect("read the refs");
        let upstream = name("refs/remotes/origin/main");
        assert_eq!(snapshot.refs[0].upstream.as_ref(), Some(&upstream));
        let origin = origin(&snapshot, "refs/remotes/origin/main");
        assert_eq!(origin.as_deref(), Ok("refs/heads/main of origin"));
    }
}
