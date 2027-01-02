use crate::{Range, RangeKind, Repository, WalkEvent, WalkOrder, WalkRequest};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// `main` and `side` have one commit each of their own, on top of `second`.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit("first");
    fixture.commit("second");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit("on side");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit("on main");
    fixture
}

/// The subjects of the commits in a range, in alphabetical order.
fn subjects(left: &str, right: &str, kind: RangeKind) -> Vec<String> {
    subjects_in(&fixture(), left, right, kind)
}

fn subjects_in(fixture: &Fixture, left: &str, right: &str, kind: RangeKind) -> Vec<String> {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let range = Range {
        left: left.into(),
        right: right.into(),
        kind,
    };
    let ends = repository.range(&range).expect("resolve the range");
    let request = WalkRequest {
        tips: ends.tips,
        hidden: ends.hidden,
        order: WalkOrder::Time,
    };
    let mut subjects: Vec<String> = Vec::new();
    let walked = repository.walk(&request, &Cancel::default(), |event| {
        match event {
            WalkEvent::Restarted => subjects.clear(),
            WalkEvent::Commits(commits) => {
                subjects.extend(commits.iter().map(|commit| commit.subject.to_string()));
            }
        }
        Ok(())
    });
    walked.expect("walk the range");
    subjects.sort();
    subjects
}

#[test]
fn two_dots_leave_out_what_the_left_side_has() {
    assert_eq!(subjects("main", "side", RangeKind::Difference), ["on side"]);
    assert_eq!(
        subjects("side~2", "side", RangeKind::Difference),
        ["on side", "second"],
    );
}

#[test]
fn three_dots_leave_out_what_both_sides_have() {
    let kind = RangeKind::Symmetric {
        with_merge_bases: false,
    };
    assert_eq!(subjects("main", "side", kind), ["on main", "on side"]);
}

#[test]
fn the_common_ancestor_can_be_listed_too() {
    let kind = RangeKind::Symmetric {
        with_merge_bases: true,
    };
    let expected = ["on main", "on side", "second"];
    assert_eq!(subjects("main", "side", kind), expected);
}

#[test]
fn an_end_that_names_nothing_is_an_error() {
    let fixture = fixture();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let range = Range {
        left: "main".into(),
        right: "nowhere".into(),
        kind: RangeKind::Difference,
    };
    assert!(repository.range(&range).is_err());
}

#[test]
fn the_histories_of_a_shallow_clone_can_part_where_they_end() {
    let source = fixture();
    let clone = Fixture::empty_directory();
    let address = format!("file://{}", source.path().display());
    let arguments = ["clone", "--quiet", "--no-single-branch", "--depth=2"];
    clone.git(arguments.into_iter().chain([&*address, "."]));
    for (with_merge_bases, expected) in [
        (false, &["on main", "on side"][..]),
        (true, &["on main", "on side", "second"]),
    ] {
        let kind = RangeKind::Symmetric { with_merge_bases };
        let found = subjects_in(&clone, "main", "origin/side", kind);
        assert_eq!(found, expected);
    }
}
