use super::{KeptFilter, Opened};
use crate::{
    notice::{Notice, Severity},
    user::User,
};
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
fn a_remote_branch_suggests_a_name_without_that_of_the_remote() {
    let fixture = with_remotes();
    let opened = open(&fixture);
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
    fixture.git(["config", "gitg.mainline", ""]);
    assert_eq!(mainline(), []);
}

/// A list does not say where such a name ends.
#[test]
fn a_mainline_can_have_a_comma_in_its_name() {
    let fixture = with_commit();
    fixture.git(["branch", "a,b"]);
    let mainline = || open(&fixture).settings.mainline;
    let list = "refs/heads/main,refs/heads/a,b,refs/heads/c,refs/heads/gone,x";
    fixture.git(["config", "gitg.mainline", list]);
    let expected = [
        "refs/heads/main",
        "refs/heads/a,b",
        "refs/heads/c",
        "refs/heads/gone",
    ];
    assert_eq!(mainline(), expected.map(name));
}

fn with_commit() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit("first");
    fixture
}

#[test]
fn a_bare_repository_is_in_no_folder() {
    let fixture = Fixture::empty_directory();
    fixture.git(["init", "--quiet", "--bare", "."]);
    let user = User {
        home: fixture.path().parent().unwrap().to_owned(),
        config_file: None,
        dictionaries: gitgrs_spelling::Places::default(),
        trash: None,
    };
    let heading = open(&fixture).heading(&user);
    assert!(!heading.title.contains('('), "{}", heading.title);
}

#[test]
fn a_repository_differs_by_its_refs_and_by_its_settings() {
    let fixture = with_commit();
    let before = open(&fixture);
    assert!(!before.differs_from(&open(&fixture)));
    fixture.git(["tag", "v1"]);
    let tagged = open(&fixture);
    assert!(tagged.differs_from(&before));
    fixture.git(["config", "gitg.main-remote", "other"]);
    assert!(open(&fixture).differs_from(&tagged));
}

#[test]
fn the_main_remote_is_the_one_that_the_configuration_names() {
    let fixture = with_commit();
    let remote = || {
        let remote = open(&fixture).settings.main_remote;
        remote.map(|remote| remote.as_bstr().to_string())
    };
    assert_eq!(remote(), None);
    fixture.git(["config", "gitg.main-remote", "upstream"]);
    assert_eq!(remote().as_deref(), Some("upstream"));
    fixture.git(["config", "gitg.main-remote", ""]);
    assert_eq!(remote(), None);
}

#[test]
fn a_filter_counts_only_if_it_is_kept() {
    let fixture = with_commit();
    let filter = || open(&fixture).settings.filter;
    fixture.git(["config", "gitg.filter.path", "src docs"]);
    fixture.git(["config", "gitg.filter.decorated", "true"]);
    assert_eq!(filter(), KeptFilter::default());
    fixture.git(["config", "gitg.filter.path-use-repo-config", "true"]);
    let expected = KeptFilter {
        is_kept: true,
        paths: "src docs".into(),
        only_labelled: true,
    };
    assert_eq!(filter(), expected);
}

#[test]
fn a_mistake_in_the_configuration_is_a_warning() {
    let fixture = with_commit();
    let complaint = || open(&fixture).settings.complaint();
    assert_eq!(complaint(), None);
    fixture.git(["config", "gitg.custom-link.Bad.regexp", "("]);
    fixture.git(["config", "gitg.custom-link.Bad.replacement", "x"]);
    let Some(Notice {
        title, severity, ..
    }) = complaint()
    else {
        panic!("nothing is said about the pattern");
    };
    assert_eq!(title, "The custom link “Bad” is left out");
    assert_eq!(severity, Severity::Warning);
}
