use super::{Arrangement, Group, Mark, RowKey, Section, divergence_text, rows, tips};
use gitgrs_fixture::Fixture;
use gitgrs_git::{CommitId, Divergence, RefName, RefSnapshot, RemoteName, Repository};
use gitgrs_settings::RefOrder;
use pretty_assertions::assert_eq;
use std::{collections::HashSet, fs};

fn read(fixture: &Fixture) -> (Repository, RefSnapshot) {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let snapshot = repository.refs().expect("read the refs");
    (repository, snapshot)
}

/// `main` is the newest branch and has an upstream that is ahead of it, `Old` and `a/new` are
/// older branches, and there is one of everything else.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    let at = |date: u32, message: &str| {
        let date = format!("{date} +0000");
        let name = format!("user.name={message}");
        fixture.write(message, &date);
        fixture.git(["add", message]);
        fixture.git([
            "-c", &name, "commit", "--quiet", "--date", &date, "-m", message,
        ]);
    };
    at(1, "one");
    fixture.git(["branch", "Old"]);
    fixture.git(["branch", "a/new"]);
    fixture.git(["tag", "v1"]);
    fixture.git(["remote", "add", "origin", "."]);
    fixture.git(["remote", "add", "Backup", "."]);
    fixture.git(["commit", "--allow-empty", "--quiet", "-m", "upstream"]);
    fixture.git(["update-ref", "refs/remotes/origin/main", "HEAD"]);
    fixture.git(["update-ref", "refs/remotes/origin/a/b", "HEAD"]);
    fixture.git(["reset", "--quiet", "--hard", "HEAD~"]);
    fixture.git(["config", "branch.main.remote", "origin"]);
    fixture.git(["config", "branch.main.merge", "refs/heads/main"]);
    fixture.write("one", "changed");
    fixture.git(["stash"]);
    fixture.git(["update-ref", "refs/notes/x", "HEAD"]);
    fixture
}

fn remote(name: &str) -> RemoteName {
    RemoteName::new(name).expect("a valid name")
}

fn arrangement(open: impl IntoIterator<Item = RowKey>) -> Arrangement {
    Arrangement {
        order: RefOrder::Name,
        hide_unknown: false,
        has_groups: true,
        main_remote: Some(remote("origin")),
        open: open.into_iter().collect::<HashSet<_>>(),
    }
}

fn sections() -> [RowKey; 4] {
    [
        Section::Branches,
        Section::Remotes,
        Section::Tags,
        Section::Stashes,
    ]
    .map(RowKey::Section)
}

/// Each row as its label, indented, with a star if it is marked.
fn outline(snapshot: &RefSnapshot, arrangement: &Arrangement) -> Vec<String> {
    let rows = rows(snapshot, arrangement).into_iter();
    rows.map(|row| {
        let indent = "  ".repeat(row.depth.into());
        let mark = match row.mark {
            Some(Mark::Chosen) => "*",
            Some(Mark::Broken) => "!",
            None => "",
        };
        let count = row.count.map(|count| format!(" ({count})"));
        format!("{indent}{}{mark}{}", row.label, count.unwrap_or_default())
    })
    .collect()
}

#[test]
fn rows_are_listed_under_their_headers() {
    let (_, snapshot) = read(&fixture());
    let open = sections()
        .into_iter()
        .chain([RowKey::Remote(remote("origin"))]);
    let expected = [
        "All commits",
        "refs/notes/x",
        "Branches",
        "  main*",
        "  Old",
        "  a/new",
        "Remotes",
        "  Backup",
        "  origin*",
        "    main",
        "    a/b",
        "Tags",
        "  v1",
        "Stash",
        "  stash@{0}",
    ];
    assert_eq!(outline(&snapshot, &arrangement(open)), expected);
}

#[test]
fn a_closed_header_hides_what_is_under_it() {
    let (_, snapshot) = read(&fixture());
    let arrangement = Arrangement {
        hide_unknown: true,
        ..arrangement([RowKey::Remote(remote("origin"))])
    };
    let expected = ["All commits", "Branches", "Remotes", "Tags", "Stash"];
    assert_eq!(outline(&snapshot, &arrangement), expected);
}

#[test]
fn the_last_activity_comes_first() {
    let (_, mut snapshot) = read(&fixture());
    let activities = [
        ("refs/heads/Old", 5),
        ("refs/heads/a/new", 9),
        ("refs/heads/main", 5),
    ];
    for (name, activity) in activities {
        let name = RefName::new(name).expect("a valid name");
        let mut refs = snapshot.refs.iter_mut();
        let reference = refs.find(|reference| reference.name == name);
        reference.expect("it exists").last_activity = Some(activity);
    }
    let arrangement = Arrangement {
        order: RefOrder::LastActivity,
        ..arrangement([RowKey::Section(Section::Branches)])
    };
    let outline = outline(&snapshot, &arrangement);
    assert_eq!(outline[2..6], ["Branches", "  a/new", "  main*", "  Old"]);
}

#[test]
fn a_detached_head_is_a_row() {
    let fixture = fixture();
    fixture.git(["checkout", "--quiet", "--detach"]);
    let (_, snapshot) = read(&fixture);
    let outline = outline(
        &snapshot,
        &arrangement([RowKey::Section(Section::Branches)]),
    );
    assert_eq!(outline[2..5], ["Branches", "  HEAD", "  main"]);
}

#[test]
fn a_row_starts_from_what_it_stands_for() {
    let fixture = fixture();
    let (repository, snapshot) = read(&fixture);
    let commit = |name: &str| repository.resolve(name.into()).expect("it exists");
    let reference = |name: &str| RowKey::Ref(RefName::new(name).expect("a valid name"));
    let (one, upstream, stash) = (commit("main"), commit("origin/main"), commit("stash"));
    let cases: [(RowKey, bool, &[CommitId]); 11] = [
        (RowKey::AllCommits, false, &[one, upstream, stash]),
        (reference("refs/heads/main"), true, &[one, upstream]),
        (reference("refs/heads/main"), false, &[one]),
        (reference("refs/heads/Old"), true, &[one]),
        (RowKey::Section(Section::Branches), true, &[one, upstream]),
        (RowKey::Section(Section::Branches), false, &[one]),
        (RowKey::Section(Section::Remotes), true, &[upstream]),
        (RowKey::Remote(remote("Backup")), true, &[]),
        (RowKey::Remote(remote("origin")), true, &[upstream]),
        (RowKey::Section(Section::Tags), true, &[one]),
        (RowKey::Stash(stash), true, &[stash]),
    ];
    for (key, with_upstream, expected) in cases {
        assert_eq!(tips(&snapshot, &key, with_upstream), expected, "{key:?}");
    }
}

#[test]
fn a_divergence_names_only_what_there_is() {
    let text = |ahead, behind| divergence_text(Divergence { ahead, behind });
    assert_eq!(text(0, 0), None);
    assert_eq!(text(2, 0).as_deref(), Some("2 ahead"));
    assert_eq!(text(0, 6).as_deref(), Some("6 behind"));
    assert_eq!(text(1, 3).as_deref(), Some("1 ahead, 3 behind"));
}

#[test]
fn a_ref_that_leads_to_no_commit_is_a_row() {
    let fixture = fixture();
    fixture.git(["tag", "file", "HEAD:one"]);
    fixture.write(
        ".git/refs/heads/broken",
        "0123456789012345678901234567890123456789\n",
    );
    let (_, snapshot) = read(&fixture);
    let open = [Section::Branches, Section::Tags].map(RowKey::Section);
    let arrangement = arrangement(open);
    let outline = outline(&snapshot, &arrangement);
    let expected = ["Branches", "  broken!", "  main*", "  Old", "  a/new"];
    assert_eq!(outline[2..7], expected);
    assert_eq!(outline[8..11], ["Tags", "  file", "  v1"]);
    let hint = |label: &str| {
        let mut rows = rows(&snapshot, &arrangement).into_iter();
        let row = rows.find(|row| row.label == label);
        row.and_then(|row| row.hint).expect("it has one")
    };
    assert!(hint("broken").starts_with("This leads to no commit: "));
    assert!(hint("file").starts_with("Points at the file "));
}

/// Whether or not a remote is configured for them, and each of them once.
#[test]
fn every_remote_branch_has_one_row() {
    let fixture = Fixture::new();
    fixture.commit("first");
    for name in ["team", "team/one"] {
        fixture.git(["config", &format!("remote.{name}.url"), "/nowhere"]);
    }
    for name in ["team/main", "team/one/main", "svn/trunk", "trunk"] {
        fixture.git(["update-ref", &format!("refs/remotes/{name}"), "HEAD"]);
    }
    let (_, snapshot) = read(&fixture);
    let remotes = ["team", "team/one"].map(|name| RowKey::Remote(remote(name)));
    let open = remotes.into_iter().chain(sections());
    let arrangement = arrangement(open);
    let expected = [
        "Remotes",
        "  team",
        "    main",
        "  team/one",
        "    main",
        "  svn/trunk",
        "  trunk",
        "Tags",
    ];
    assert_eq!(outline(&snapshot, &arrangement)[3..11], expected);
    // The arrow keys find the way by the keys, and would go round in a circle.
    let rows = rows(&snapshot, &arrangement);
    let keys: HashSet<_> = rows.iter().map(|row| &row.key).collect();
    assert_eq!(keys.len(), rows.len());
}

/// Branches with prefixes, here and in two remotes. `fixes/one` is checked out.
fn with_prefixes() -> (Fixture, Repository, RefSnapshot) {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    for name in ["fix/two/three", "Fix/one", "lonely/one", "fix"] {
        let name = name.replace("fix/", "fixes/");
        fixture.git(["branch", &name]);
    }
    fixture.git(["switch", "--quiet", "--create", "fixes/one"]);
    for remote in ["origin", "Backup"] {
        fixture.git(["remote", "add", remote, "."]);
    }
    for name in ["origin/fixes/a", "origin/fixes/b", "Backup/fixes/c"] {
        fixture.git(["update-ref", &format!("refs/remotes/{name}"), "HEAD"]);
    }
    let (repository, snapshot) = read(&fixture);
    (fixture, repository, snapshot)
}

fn group_of(snapshot: &RefSnapshot, name: &str) -> Option<Group> {
    let name = RefName::new(name).expect("a valid name");
    Group::of(&name, snapshot)
}

fn open_headers() -> Vec<RowKey> {
    let remotes = ["origin", "Backup"].map(|name| RowKey::Remote(remote(name)));
    sections().into_iter().chain(remotes).collect()
}

#[test]
fn branches_with_the_same_prefix_are_under_a_header_of_their_own() {
    let (_fixture, _, snapshot) = with_prefixes();
    let closed = [
        "Branches",
        "  fix",
        "  main",
        "  Fix/one",
        "  fixes/* (2)",
        "  lonely/one",
        "Remotes",
        "  Backup",
        "    fixes/c",
        "  origin*",
        "    fixes/ (2)",
        "Tags",
        "Stash",
    ];
    assert_eq!(
        outline(&snapshot, &arrangement(open_headers()))[1..],
        closed,
    );
    let groups = [
        group_of(&snapshot, "refs/heads/fixes/one"),
        group_of(&snapshot, "refs/remotes/origin/fixes/a"),
    ];
    let groups = groups.map(|group| RowKey::Group(group.expect("two branches share it")));
    let open = arrangement(open_headers().into_iter().chain(groups));
    let rows = outline(&snapshot, &open);
    assert_eq!(rows[5..8], ["  fixes/ (2)", "    one*", "    two/three"]);
    assert_eq!(rows[13..16], ["    fixes/ (2)", "      a", "      b"]);
}

#[test]
fn every_branch_is_on_its_own_without_groups() {
    let (_fixture, _, snapshot) = with_prefixes();
    let arrangement = Arrangement {
        has_groups: false,
        ..arrangement(open_headers())
    };
    let rows = outline(&snapshot, &arrangement);
    let expected = [
        "  Fix/one",
        "  fixes/one*",
        "  fixes/two/three",
        "  lonely/one",
    ];
    assert_eq!(rows[4..8], expected);
    assert!(rows.contains(&"    fixes/b".to_owned()));
}

#[test]
fn a_branch_in_a_group_says_its_whole_name() {
    let (_fixture, _, snapshot) = with_prefixes();
    let group = group_of(&snapshot, "refs/heads/fixes/one").expect("it is in one");
    let open = arrangement([RowKey::Section(Section::Branches), RowKey::Group(group)]);
    let hint = |label: &str| {
        let mut rows = rows(&snapshot, &open).into_iter();
        rows.find(|row| row.label == label).expect("a row").hint
    };
    assert_eq!(hint("two/three").as_deref(), Some("fixes/two/three"));
    assert_eq!(hint("lonely/one"), None);
}

#[test]
fn a_group_stands_where_its_latest_branch_would() {
    let (_fixture, _, mut snapshot) = with_prefixes();
    let activities = [("main", 5), ("fixes/two/three", 9), ("lonely/one", 7)];
    for (name, activity) in activities {
        let name = RefName::new(format!("refs/heads/{name}")).expect("a valid name");
        let mut refs = snapshot.refs.iter_mut();
        let reference = refs.find(|reference| reference.name == name);
        reference.expect("it exists").last_activity = Some(activity);
    }
    for reference in &mut snapshot.refs {
        let is_dated = activities
            .iter()
            .any(|(name, _)| reference.name.short() == *name);
        reference.last_activity = reference.last_activity.filter(|_| is_dated);
    }
    let group = group_of(&snapshot, "refs/heads/fixes/one").expect("it is in one");
    let arrangement = Arrangement {
        order: RefOrder::LastActivity,
        ..arrangement([RowKey::Section(Section::Branches), RowKey::Group(group)])
    };
    let expected = [
        "  fixes/ (2)",
        "    two/three",
        "    one*",
        "  lonely/one",
        "  main",
    ];
    assert_eq!(outline(&snapshot, &arrangement)[2..7], expected);
}

#[test]
fn a_group_starts_from_its_branches() {
    let (fixture, _, _) = with_prefixes();
    let tip = |name: &str| {
        fixture.git(["switch", "--quiet", "--detach", "main"]);
        fixture.commit(name);
        fixture.git(["branch", "--force", name]);
    };
    for name in ["fixes/one", "fixes/two/three", "lonely/one"] {
        tip(name);
    }
    let (repository, snapshot) = read(&fixture);
    let group = group_of(&snapshot, "refs/heads/fixes/one").expect("it is in one");
    let commits = ["fixes/one", "fixes/two/three"]
        .map(|name| repository.resolve(name.into()).expect("it exists"));
    assert_eq!(tips(&snapshot, &RowKey::Group(group), true), commits);
}

#[test]
fn a_prefix_is_bytes() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    let id = fixture.git(["rev-parse", "HEAD"]);
    let refs = [&b"caf\xE9/a"[..], b"caf\xE9/b", b"caf\xE8/a"];
    let lines = refs.map(|name| [id.as_bytes(), b" refs/heads/", name, b"\n"].concat());
    fs::write(fixture.join(".git/packed-refs"), lines.concat()).expect("write the refs");
    let (_, snapshot) = read(&fixture);
    let rows = outline(
        &snapshot,
        &arrangement([RowKey::Section(Section::Branches)]),
    );
    assert_eq!(rows[2..5], ["  main*", "  caf�/a", "  caf�/ (2)"]);
}

/// Of a remote whose name begins with that of another, and of no remote that is configured.
#[test]
fn a_group_has_only_the_branches_of_its_place() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    for name in ["team", "team/one"] {
        fixture.git(["config", &format!("remote.{name}.url"), "/nowhere"]);
    }
    let names = [
        "heads/svn/a",
        "remotes/team/svn/a",
        "remotes/team/one/svn/a",
        "remotes/team/one/svn/b",
        "remotes/svn/a",
        "remotes/svn/b",
        "remotes/svn/c",
    ];
    for name in names {
        fixture.git(["update-ref", &format!("refs/{name}"), "HEAD"]);
    }
    let (_, snapshot) = read(&fixture);
    let remotes = ["team", "team/one"].map(|name| RowKey::Remote(remote(name)));
    assert_eq!(group_of(&snapshot, "refs/heads/svn/a"), None);
    let group = group_of(&snapshot, "refs/remotes/svn/a").expect("it is in one");
    let headers = remotes.into_iter().chain([RowKey::Group(group)]);
    let arrangement = arrangement(headers.chain(sections()));
    let expected = [
        "  svn/a",
        "Remotes",
        "  team",
        "    svn/a",
        "  team/one",
        "    svn/ (2)",
        "  svn/ (3)",
        "    a",
        "    b",
        "    c",
        "Tags",
    ];
    assert_eq!(outline(&snapshot, &arrangement)[3..14], expected);
}

#[test]
fn a_broken_branch_in_a_group_is_marked() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    fixture.git(["branch", "fix/one"]);
    fixture.write(".git/refs/heads/fix/two", format!("{}\n", "1".repeat(40)));
    let (_, snapshot) = read(&fixture);
    let group = group_of(&snapshot, "refs/heads/fix/two").expect("it is in one");
    let arrangement = arrangement([RowKey::Section(Section::Branches), RowKey::Group(group)]);
    let mut rows = rows(&snapshot, &arrangement).into_iter();
    let broken = rows.find(|row| row.label == "two").expect("a row");
    assert_eq!(broken.mark, Some(Mark::Broken));
    let hint = broken.hint.expect("it has one");
    assert!(hint.starts_with("fix/two\nThis leads to no commit: "));
}
