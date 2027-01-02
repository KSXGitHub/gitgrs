use super::{Contribution, ContributionSearch};
use crate::{CommitId, GitError, Repository, Role};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// Commit as somebody, a minute after the commit before. Returns the commit.
fn commit(fixture: &Fixture, minute: u8, author: &str, committer: &str) -> String {
    let date = format!("2024-01-01T00:{minute:02}:00Z");
    fixture.git([
        "-c",
        &format!("user.email={committer}"),
        "-c",
        &format!("author.email={author}"),
        "commit",
        "--quiet",
        "--allow-empty",
        "--message=Work",
        &format!("--date={date}"),
    ]);
    fixture.git(["rev-parse", "HEAD"])
}

fn id(repository: &Repository, hash: &str) -> CommitId {
    repository.resolve(hash.into()).expect("find the commit")
}

/// The newest contribution in the history of one commit.
fn newest(
    repository: &Repository,
    search: &ContributionSearch<'_>,
    tip: &str,
) -> Vec<Option<Contribution>> {
    let histories = [vec![id(repository, tip)]];
    let found = repository.newest_contributions(search, &histories, &Cancel::default());
    found.expect("read the history")
}

#[test]
fn the_newest_commit_of_an_address_is_found() {
    let fixture = Fixture::new();
    let first = commit(&fixture, 1, "ada@example.com", "ada@example.com");
    let second = commit(&fixture, 2, "Ada@Example.com", "bob@example.com");
    let third = commit(&fixture, 3, "bob@example.com", "ada@example.com");
    let last = commit(&fixture, 4, "bob@example.com", "bob@example.com");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let both = &[Role::Author, Role::Committer][..];
    for (roles, except, limit, expected) in [
        (both, &last, 9, Some((&third, Role::Committer))),
        (both, &third, 9, Some((&second, Role::Author))),
        (&both[..1], &last, 9, Some((&second, Role::Author))),
        (&both[..1], &second, 9, Some((&first, Role::Author))),
        (both, &last, 1, None),
    ] {
        let search = ContributionSearch {
            email: "ada@example.com".into(),
            roles,
            except: Some(id(&repository, except)),
            limit,
        };
        let found = newest(&repository, &search, &last);
        let expected = expected.map(|(hash, role)| Contribution {
            commit: id(&repository, hash),
            role,
        });
        assert_eq!(found, [expected]);
    }
}

#[test]
fn a_search_can_be_cancelled() {
    let fixture = Fixture::new();
    let last = commit(&fixture, 1, "ada@example.com", "ada@example.com");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let last = id(&repository, &last);
    let search = ContributionSearch {
        email: "bob@example.com".into(),
        roles: &[Role::Author],
        except: None,
        limit: 9,
    };
    let cancel = Cancel::default();
    cancel.cancel();
    let stopped = repository.newest_contributions(&search, &[vec![last]], &cancel);
    assert!(matches!(stopped, Err(GitError::Cancelled)));
    let stopped = repository.reaches(&[last], last, 9, &cancel);
    assert!(matches!(stopped, Err(GitError::Cancelled)));
}

/// Both histories begin with the same commit.
#[test]
fn each_history_has_a_newest_commit_of_its_own() {
    let fixture = Fixture::new();
    let first = commit(&fixture, 1, "ada@example.com", "bob@example.com");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    let side = commit(&fixture, 2, "bob@example.com", "bob@example.com");
    fixture.git(["switch", "--quiet", "main"]);
    let main = commit(&fixture, 3, "ada@example.com", "bob@example.com");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let search = ContributionSearch {
        email: "ada@example.com".into(),
        roles: &[Role::Author],
        except: None,
        limit: 9,
    };
    let histories = [&side, &main, &side].map(|tip| vec![id(&repository, tip)]);
    let mut histories = Vec::from(histories);
    // A remote from which nothing was fetched, and more of them than one walk can tell apart.
    histories.push(Vec::new());
    histories.resize(70, vec![id(&repository, &main)]);
    let found = repository.newest_contributions(&search, &histories, &Cancel::default());
    let found = found.expect("read the histories").into_iter();
    let found: Vec<_> = found.map(|found| found.map(|found| found.commit)).collect();
    let [first, main] = [&first, &main].map(|hash| Some(id(&repository, hash)));
    assert_eq!(found[..5], [first, main, first, None, main]);
    assert_eq!(found[5..], [main; 65]);
}

#[test]
fn a_commit_reaches_itself_and_what_came_before() {
    let fixture = Fixture::new();
    let [first, second, third] =
        [1, 2, 3].map(|minute| commit(&fixture, minute, "ada@example.com", "ada@example.com"));
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let [first, second, third] = [first, second, third].map(|hash| id(&repository, &hash));
    for (tips, commit, limit, expected) in [
        (&[second][..], second, 9, true),
        (&[second], first, 9, true),
        (&[second], third, 9, false),
        (&[second, third], third, 9, true),
        (&[], first, 9, false),
        (&[third], first, 2, false),
    ] {
        let found = repository.reaches(tips, commit, limit, &Cancel::default());
        assert_eq!(found.expect("read the history"), expected);
    }
}
