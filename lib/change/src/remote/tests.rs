use super::{add_remote, forget_remote_branch, remove_remote, rename_remote, set_remote_url};
use crate::{
    ChangeError,
    testing::{log, new_fixture, open},
};
use bstr::ByteSlice;
use gitgrs_fixture::Fixture;
use gitgrs_git::{RefName, RemoteName};
use pretty_assertions::assert_eq;
use std::{ffi::OsStr, fs, os::unix::ffi::OsStrExt};

fn remote(name: &str) -> RemoteName {
    RemoteName::new(name).unwrap()
}

/// A repository whose remote `origin` has the branches `main` and `topic`, and
/// whose branches `main` and `other` follow them.
fn cloned() -> Fixture {
    let fixture = new_fixture();
    fixture.commit("first");
    for arguments in [
        "remote add origin /origin",
        "update-ref --create-reflog -m fetch refs/remotes/origin/main HEAD",
        "update-ref refs/remotes/origin/topic HEAD",
        "symbolic-ref refs/remotes/origin/HEAD refs/remotes/origin/main",
        "branch --quiet --set-upstream-to origin/main",
        "branch --quiet --track other origin/topic",
        "config branch.main.pushRemote origin",
        "config branch.main.rebase true",
        "config remote.pushDefault origin",
        "config gitg.main-remote origin",
    ] {
        fixture.git(arguments.split(' '));
    }
    fixture
}

fn copy_and_git(fixture: &Fixture, arguments: &[&str]) -> Fixture {
    let reference = Fixture::empty_directory();
    crate::testing::copy(fixture, &reference);
    reference.git(arguments);
    reference
}

/// The references and what the configuration says about remotes.
fn described(fixture: &Fixture) -> (String, Vec<String>) {
    let config = fixture.git(["config", "--local", "--list"]);
    let mut settings: Vec<String> = config
        .lines()
        .filter(|line| !line.starts_with("gitg."))
        .map(str::to_owned)
        .collect();
    settings.sort();
    let refs = fixture.git([
        "for-each-ref",
        "--format=%(refname) %(objectname) %(symref)",
    ]);
    (refs, settings)
}

#[test]
fn an_added_remote_is_the_one_that_git_adds() {
    let fixture = new_fixture();
    let reference = copy_and_git(&fixture, &["remote", "add", "origin", "/a b"]);
    add_remote(&open(&fixture), &remote("origin"), b" /a b\n".into()).unwrap();
    assert_eq!(described(&fixture), described(&reference));
}

#[test]
fn a_remote_needs_a_name_of_its_own_and_a_url() {
    let fixture = cloned();
    let repository = open(&fixture);
    let origin = remote("origin");
    assert!(matches!(
        add_remote(&repository, &origin, b"/other".into()),
        Err(ChangeError::RemoteExists(name)) if name == origin
    ));
    let empty = add_remote(&repository, &remote("new"), b" ".into());
    assert!(matches!(empty, Err(ChangeError::EmptyUrl)));
    let empty = set_remote_url(&repository, &origin, b"".into());
    assert!(matches!(empty, Err(ChangeError::EmptyUrl)));
}

#[test]
fn a_remote_that_does_not_exist_cannot_be_changed() {
    let fixture = new_fixture();
    let repository = open(&fixture);
    let (none, other) = (remote("none"), remote("other"));
    for outcome in [
        set_remote_url(&repository, &none, b"/url".into()),
        rename_remote(&repository, &none, &other, None),
        remove_remote(&repository, &none),
    ] {
        assert!(matches!(&outcome, Err(ChangeError::NoSuchRemote(name)) if *name == none));
    }
}

#[test]
fn the_url_is_set_as_it_is_written_whatever_replaces_it() {
    let fixture = cloned();
    fixture.git(["config", "url./long/.insteadOf", "s:"]);
    fixture.git(["config", "remote.origin.pushurl", "/push"]);
    set_remote_url(&open(&fixture), &remote("origin"), b"s:new".into()).unwrap();
    assert_eq!(
        fixture.git(["config", "--get-all", "remote.origin.url"]),
        "s:new",
    );
    assert_eq!(fixture.git(["remote", "get-url", "origin"]), "/long/new");
    assert_eq!(
        fixture.git(["remote", "get-url", "--push", "origin"]),
        "/push",
    );
}

/// Git refuses to set one, as it fetches from the first and pushes to all of them.
#[test]
fn one_url_does_not_replace_several() {
    let fixture = cloned();
    fixture.git(["config", "--add", "remote.origin.url", "/mirror"]);
    let config = fixture.read(".git/config");
    let arguments = ["remote", "set-url", "origin", "/new"];
    let theirs = fixture.try_git_in(fixture.path(), arguments);
    assert!(!theirs.status.success());
    let ours = set_remote_url(&open(&fixture), &remote("origin"), b"/new".into());
    assert!(
        matches!(&ours, Err(ChangeError::SeveralUrls(name)) if *name == remote("origin")),
        "{ours:?}",
    );
    assert_eq!(fixture.read(".git/config"), config);
}

#[test]
fn renaming_a_remote_moves_everything_that_names_it() {
    for name in ["upstream", "origin/mirror", "orig"] {
        let fixture = cloned();
        let reference = copy_and_git(&fixture, &["remote", "rename", "origin", name]);
        rename_remote(&open(&fixture), &remote("origin"), &remote(name), None).unwrap();
        assert_eq!(described(&fixture), described(&reference), "{name}");
        assert_eq!(fixture.git(["config", "gitg.main-remote"]), name);
        let log = fs::read(fixture.join(format!(".git/logs/refs/remotes/{name}/main"))).unwrap();
        assert_eq!(log.lines().count(), 2, "{name}");
    }
}

#[test]
fn renaming_a_remote_never_replaces_another_one() {
    let fixture = cloned();
    fixture.git(["remote", "add", "other", "/other"]);
    let before = described(&fixture);
    let outcome = rename_remote(&open(&fixture), &remote("origin"), &remote("other"), None);
    assert!(matches!(outcome, Err(ChangeError::RemoteExists(name)) if name == remote("other")));
    assert_eq!(described(&fixture), before);
}

#[test]
fn a_fetch_to_somewhere_else_survives_a_rename() {
    let fixture = cloned();
    let notes = "+refs/notes/*:refs/notes/origin/*";
    fixture.git(["config", "--add", "remote.origin.fetch", notes]);
    rename_remote(&open(&fixture), &remote("origin"), &remote("new"), None).unwrap();
    assert_eq!(
        fixture.git(["config", "--get-all", "remote.new.fetch"]),
        format!("+refs/heads/*:refs/remotes/new/*\n{notes}"),
    );
}

#[test]
fn removing_a_remote_leaves_nothing_of_it() {
    let fixture = cloned();
    let reference = copy_and_git(&fixture, &["remote", "remove", "origin"]);
    remove_remote(&open(&fixture), &remote("origin")).unwrap();
    assert_eq!(described(&fixture), described(&reference));
    let config = fixture.read(".git/config");
    assert!(!config.contains_str("origin"), "{}", config.as_bstr());
}

#[test]
fn a_remote_can_have_a_name_that_windows_forbids() {
    let fixture = cloned();
    let branches = || fixture.git(["for-each-ref", "--format=%(refname)", "refs/remotes"]);
    let before = branches();
    rename_remote(&open(&fixture), &remote("origin"), &remote("aux"), None).unwrap();
    assert_eq!(branches(), before.replace("/origin/", "/aux/"));
    rename_remote(&open(&fixture), &remote("aux"), &remote("origin"), None).unwrap();
    assert_eq!(branches(), before);
    fixture.git(["remote", "rename", "origin", "nul"]);
    remove_remote(&open(&fixture), &remote("nul")).unwrap();
    assert_eq!(branches(), "");
}

/// Recent versions of git refuse to add such a remote, but go on with one that is there.
#[test]
fn a_remote_whose_name_continues_another_one_is_left_alone() {
    let fixture = cloned();
    fixture.git(["config", "remote.origin/mirror.url", "/mirror"]);
    let refspec = "+refs/heads/*:refs/remotes/origin/mirror/*";
    fixture.git(["config", "remote.origin/mirror.fetch", refspec]);
    fixture.git(["update-ref", "refs/remotes/origin/mirror/main", "HEAD"]);
    remove_remote(&open(&fixture), &remote("origin")).unwrap();
    assert_eq!(fixture.git(["remote"]), "origin/mirror");
    assert_eq!(
        fixture.git(["for-each-ref", "--format=%(refname)", "refs/remotes"]),
        "refs/remotes/origin/mirror/main",
    );
}

/// The reference `origin/x` can be written, and git does not know the file `junk`,
/// which keeps the directory `origin/y` from making way for the next one.
#[test]
fn a_rename_that_fails_half_way_is_taken_back() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git(["remote", "add", "origin/x", "/origin"]);
    for branch in ["x", "y"] {
        let name = format!("refs/remotes/origin/x/{branch}");
        fixture.git([
            "update-ref",
            "--create-reflog",
            "-m",
            "fetch",
            &name,
            "HEAD",
        ]);
    }
    fixture.write(".git/refs/remotes/origin/y/junk.lock", "");
    let facts = || {
        let logs =
            ["x", "y"].map(|branch| log(&fixture, &format!("refs/remotes/origin/x/{branch}")));
        (described(&fixture), logs)
    };
    let before = facts();
    rename_remote(
        &open(&fixture),
        &remote("origin/x"),
        &remote("origin"),
        None,
    )
    .unwrap_err();
    assert_eq!(facts(), before);
}

/// Nothing in the configuration of the repository itself names it.
#[test]
fn a_remote_of_another_configuration_file_takes_its_name() {
    let fixture = cloned();
    fixture.write(".git/more", "[remote \"shared\"]\n\turl = /shared\n");
    fixture.git(["config", "include.path", "more"]);
    let before = fixture.read(".git/config");
    let outcome = add_remote(&open(&fixture), &remote("shared"), "/other".into());
    assert!(
        matches!(&outcome, Err(ChangeError::RemoteExists(name)) if *name == remote("shared")),
        "{outcome:?}",
    );
    assert_eq!(fixture.read(".git/config"), before);
}

#[test]
fn the_main_branch_of_a_renamed_remote_keeps_a_name_that_is_not_utf_8() {
    let fixture = cloned();
    let branch = OsStr::from_bytes(b"refs/remotes/origin/caf\xE9");
    fixture.git([OsStr::new("update-ref"), branch, OsStr::new("HEAD")]);
    let head = OsStr::new("refs/remotes/origin/HEAD");
    fixture.git([OsStr::new("symbolic-ref"), head, branch]);
    rename_remote(&open(&fixture), &remote("origin"), &remote("other"), None).unwrap();
    assert_eq!(
        fixture.read(".git/refs/remotes/other/HEAD").as_bstr(),
        b"ref: refs/remotes/other/caf\xE9\n".as_bstr(),
    );
    fixture.git(["rev-parse", "--verify", "other/HEAD"]);
}

#[test]
fn one_branch_of_a_remote_is_forgotten_with_its_log() {
    let fixture = cloned();
    let main = RefName::new("refs/remotes/origin/main").unwrap();
    forget_remote_branch(&open(&fixture), &main).unwrap();
    let names = ["for-each-ref", "--format=%(refname)", "refs/remotes"];
    assert_eq!(fixture.git(names), "refs/remotes/origin/topic");
    assert!(!fixture.join(".git/logs/refs/remotes/origin/main").exists());
    let again = forget_remote_branch(&open(&fixture), &main);
    assert!(matches!(again, Err(ChangeError::RefMoved(name)) if name == main));
}

#[test]
fn a_remote_gets_a_name_and_a_url_at_once_or_neither() {
    let fixture = cloned();
    let (origin, upstream) = (remote("origin"), remote("upstream"));
    let rename = || {
        let url = b"/new".as_bstr();
        rename_remote(&open(&fixture), &origin, &upstream, Some(url))
    };
    fixture.git(["config", "--add", "remote.origin.url", "/mirror"]);
    let before = described(&fixture);
    let outcome = rename();
    assert!(
        matches!(&outcome, Err(ChangeError::SeveralUrls(name)) if *name == origin),
        "{outcome:?}",
    );
    assert_eq!(described(&fixture), before);
    fixture.git(["config", "--unset", "remote.origin.url", "/mirror"]);
    rename().unwrap();
    assert_eq!(fixture.git(["remote"]), "upstream");
    assert_eq!(fixture.git(["remote", "get-url", "upstream"]), "/new");
}
