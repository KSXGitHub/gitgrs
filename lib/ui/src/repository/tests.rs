use super::Opened;
use crate::user::User;
use gitgrs_fixture::Fixture;
use gitgrs_git::{RefName, Repository};
use pretty_assertions::assert_eq;

fn open(fixture: &Fixture) -> Opened {
    Opened::read(Repository::open(fixture.path()).unwrap()).unwrap()
}

fn name(name: &str) -> RefName {
    RefName::new(name).unwrap()
}

/// A repository with the remotes `team` and `team/fork`, and branches of both.
fn with_remotes() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit("first");
    for remote in ["team", "team/fork"] {
        // A newer `git remote add` refuses the second one, but a repository may still have it.
        let key = |name| format!("remote.{remote}.{name}");
        let refspec = format!("+refs/heads/*:refs/remotes/{remote}/*");
        fixture.git(["config", &key("url"), "/nowhere"]);
        fixture.git(["config", &key("fetch"), &refspec]);
    }
    for branch in ["team/main", "team/fork/topic"] {
        let name = format!("refs/remotes/{branch}");
        fixture.git(["update-ref", &name, "HEAD"]);
    }
    fixture
}

#[test]
fn a_branch_belongs_to_the_remote_with_the_longest_name() {
    let fixture = with_remotes();
    let opened = open(&fixture);
    let split = |branch| {
        let (remote, branch) = opened.split_remote(&name(branch))?;
        Some((remote.to_string(), branch.to_string()))
    };
    let pair = |remote: &str, branch: &str| Some((remote.to_owned(), branch.to_owned()));
    assert_eq!(split("refs/remotes/team/main"), pair("team", "main"));
    assert_eq!(
        split("refs/remotes/team/fork/topic"),
        pair("team/fork", "topic"),
    );
    assert_eq!(split("refs/remotes/other/main"), None);
    assert_eq!(split("refs/heads/main"), None);
    assert_eq!(opened.local_name(&name("refs/remotes/team/main")), "main");
    assert_eq!(
        opened.local_name(&name("refs/remotes/other/main")),
        "other/main",
    );
}

#[test]
fn the_refs_of_a_repository_are_looked_up_by_name() {
    let fixture = with_remotes();
    fixture.git(["config", "branch.main.remote", "team"]);
    fixture.git(["config", "branch.main.merge", "refs/heads/main"]);
    fixture.git([
        "config",
        "remote.team.fetch",
        "+refs/heads/*:refs/remotes/team/*",
    ]);
    let opened = open(&fixture);
    let head = fixture.git(["rev-parse", "HEAD"]);
    let main = name("refs/heads/main");
    assert_eq!(opened.commit_of(&main).unwrap().to_string(), head);
    assert_eq!(opened.commit_of(&name("refs/heads/gone")), None);
    let upstream = opened.upstream_of(&main);
    assert_eq!(upstream, Some(&name("refs/remotes/team/main")));
    assert_eq!(
        opened.remote_branches(),
        [
            name("refs/remotes/team/fork/topic"),
            name("refs/remotes/team/main"),
        ],
    );
}

#[test]
fn the_heading_says_where_the_user_is() {
    let fixture = Fixture::new();
    let user = User {
        home: fixture.path().parent().unwrap().to_owned(),
        config_file: None,
        dictionaries: gitgrs_spelling::Places::default(),
        trash: None,
    };
    let directory = fixture.path().file_name().unwrap().to_str().unwrap();
    let branch = || open(&fixture).heading(&user).branch;
    assert_eq!(branch(), "");
    fixture.commit("first");
    assert_eq!(branch(), "main");
    fixture.git(["switch", "--quiet", "--detach"]);
    assert_eq!(branch(), "HEAD");
    let heading = open(&fixture).heading(&user);
    assert_eq!(heading.title, format!("{directory} (~)"));
    assert_eq!(heading.window, format!("{directory} - gitgrs"));
}

#[test]
fn the_mainline_is_the_default_branch_unless_it_is_configured() {
    let fixture = Fixture::new();
    let mainline = || open(&fixture).settings.mainline;
    fixture.git(["config", "init.defaultBranch", "trunk"]);
    assert_eq!(mainline(), [name("refs/heads/trunk")]);
    let both = "refs/heads/main, refs/heads/next,,";
    fixture.git(["config", "gitg.mainline", both]);
    assert_eq!(
        mainline(),
        [name("refs/heads/main"), name("refs/heads/next")],
    );
}
