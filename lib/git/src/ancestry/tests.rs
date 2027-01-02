use crate::{CommitId, Divergence, Repository, WalkEvent, WalkOrder, WalkRequest, merge_bases};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::str::FromStr;

const SOUND: &str = "C D <c@d> 1700000000 +0700";

/// Signatures that git reads and the library does not.
const ODD: [&str; 4] = [
    "A B <a@b 1700000000 +0700",
    "A B 1700000000 +0700",
    "A B <a@b> yesterday",
    "A B <a@b> 1700000000 UTC",
];

fn id(hex: &str) -> CommitId {
    gix::ObjectId::from_str(hex).expect("an id").into()
}

fn open(fixture: &Fixture) -> Repository {
    Repository::open(fixture.path()).expect("open the repository")
}

/// Two branches of 10 commits each on a common one. Every second commit has an odd signature, the
/// common one among them.
fn odd_history() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit("root");
    let add = |message: &str, author: &str, committer: &str| {
        fixture.commit(message);
        fixture.sign(author, committer);
    };
    add("base", ODD[0], ODD[0]);
    fixture.git(["tag", "base"]);
    for branch in ["one", "other"] {
        fixture.git(["switch", "--quiet", "--create", branch, "base"]);
        for odd in ODD {
            add(branch, odd, SOUND);
            add(branch, SOUND, odd);
        }
        fixture.commit(branch);
    }
    fixture
}

#[test]
fn an_odd_signature_hides_no_commit() {
    let fixture = odd_history();
    let repository = open(&fixture);
    let listed = fixture.git(["rev-list", "--topo-order", "one"]);
    let listed: Vec<_> = listed.lines().map(id).collect();
    for order in [WalkOrder::Topology, WalkOrder::Time] {
        let request = WalkRequest {
            tips: vec![listed[0]],
            hidden: Vec::new(),
            order,
        };
        let mut walked = Vec::new();
        let result = repository.walk(&request, &Cancel::default(), |event| {
            match event {
                WalkEvent::Commits(commits) => walked.extend(commits),
                WalkEvent::Restarted => walked.clear(),
            }
            Ok(())
        });
        result.expect("list the history");
        let ids: Vec<_> = walked.iter().map(|commit| commit.id).collect();
        assert_eq!(ids, listed, "{order:?}");
        for summary in walked {
            let commit = repository.commit(summary.id).expect("read the commit");
            assert_eq!(commit.author.identity, *summary.author);
            assert_eq!(commit.committer.timestamp, summary.committed);
        }
    }
}

#[test]
fn branches_with_odd_signatures_can_be_compared() {
    let fixture = odd_history();
    let repository = open(&fixture);
    let [base, one, other] =
        ["base", "one", "other"].map(|name| id(&fixture.git(["rev-parse", name])));
    let bases = merge_bases(&repository.local(), one, other);
    assert_eq!(bases.expect("find the common commit"), [base]);
    let divergence = repository.divergence(one, other, &Cancel::default());
    let expected = Divergence {
        ahead: 9,
        behind: 9,
    };
    assert_eq!(divergence.expect("count the commits"), expected);
}

/// The commit at which the clone ends names a parent that the clone lacks.
#[test]
fn a_walk_ends_where_the_history_of_a_shallow_clone_does() {
    let source = odd_history();
    let clone = Fixture::empty_directory();
    let address = format!("file://{}", source.path().display());
    let arguments = [
        "clone",
        "--quiet",
        "--no-single-branch",
        "--depth=3",
        "--branch=one",
    ];
    clone.git(arguments.into_iter().chain([address.as_str(), "."]));
    let repository = open(&clone);
    let [one, other] = ["one", "origin/other"].map(|name| id(&clone.git(["rev-parse", name])));
    let bases = merge_bases(&repository.local(), one, other);
    assert_eq!(bases.expect("read the history"), []);
    let divergence = repository.divergence(one, other, &Cancel::default());
    let expected = Divergence {
        ahead: 3,
        behind: 3,
    };
    assert_eq!(divergence.expect("count the commits"), expected);
}
