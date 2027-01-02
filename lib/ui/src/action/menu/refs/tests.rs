use super::{Purpose, Sources};
use gitgrs_fixture::Fixture;
use gitgrs_git::{RefSnapshot, Repository};
use pretty_assertions::assert_eq;
use std::{rc::Rc, sync::Arc};

fn snapshot(fixture: &Fixture) -> Arc<RefSnapshot> {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    Arc::new(repository.refs().expect("read the refs"))
}

/// Merge into `main`.
fn merge(snapshot: &RefSnapshot) -> Purpose {
    let mut refs = snapshot.refs.iter();
    let main = refs.find(|reference| reference.name.short() == "main");
    Purpose::Merge(main.expect("a branch").clone())
}

/// `topic` and `other` lead to another commit than `main`.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit("First");
    fixture.git(["branch", "topic"]);
    fixture.git(["branch", "other"]);
    fixture.commit("Second");
    fixture
}

#[test]
fn the_lines_stay_the_same_until_the_refs_are_read_again() {
    let fixture = fixture();
    let before = snapshot(&fixture);
    let mut sources = Sources::default();
    let first = sources.lines(&before, &merge(&before));
    assert!(sources.has_any(&before, &merge(&before)));
    assert!(Rc::ptr_eq(&first, &sources.lines(&before, &merge(&before))));
    fixture.git(["branch", "--quiet", "-D", "topic", "other"]);
    let after = snapshot(&fixture);
    assert!(!sources.has_any(&after, &merge(&after)));
    assert!(sources.lines(&after, &merge(&after)).is_empty());
}

#[test]
fn each_purpose_has_lines_of_its_own() {
    let fixture = fixture();
    fixture.git(["tag", "v1", "topic"]);
    let snapshot = snapshot(&fixture);
    let main = merge(&snapshot);
    let Purpose::Merge(into) = &main else {
        panic!("{main:?}");
    };
    let pick = Purpose::CherryPick(into.commit);
    let mut sources = Sources::default();
    for (purpose, expected) in [
        (&main, &["other", "topic", "Tags"][..]),
        (&pick, &["other", "topic"]),
        (&main, &["other", "topic", "Tags"]),
    ] {
        let lines = sources.lines(&snapshot, purpose);
        let names = lines.lines.iter().map(|line| line.name(&snapshot));
        assert_eq!(names.collect::<Vec<_>>(), expected);
    }
}
