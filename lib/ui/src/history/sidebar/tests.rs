use super::{Arrangement, Mark, RowKey, Section, divergence_text, rows, tips};
use gitgrs_fixture::Fixture;
use gitgrs_git::{CommitId, Divergence, RefName, RefSnapshot, RemoteName, Repository};
use gitgrs_settings::RefOrder;
use pretty_assertions::assert_eq;
use std::collections::HashSet;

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
        format!("{indent}{}{mark}", row.label)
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
