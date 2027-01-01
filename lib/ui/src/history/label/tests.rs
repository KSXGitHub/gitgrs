use super::labels;
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use pretty_assertions::assert_eq;

fn texts(fixture: &Fixture) -> Vec<String> {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let commit = repository.resolve("HEAD".into()).expect("it exists");
    let labels = labels(&repository.refs().expect("read the refs"));
    labels[&commit]
        .iter()
        .map(|label| label.job(&label.text).text)
        .collect()
}

#[test]
fn what_is_checked_out_comes_first() {
    let fixture = Fixture::new();
    fixture.commit("one");
    for name in ["tags/a", "remotes/origin/a", "heads/a", "notes/a"] {
        fixture.git(["update-ref", &format!("refs/{name}"), "HEAD"]);
    }
    let rest = ["a", "origin/a", "a", "refs/notes/a"];
    assert_eq!(texts(&fixture), [&["HEAD -> main"], &rest[..]].concat());
    fixture.git(["checkout", "--quiet", "--detach"]);
    assert_eq!(
        texts(&fixture),
        [&["HEAD", "a", "main"], &rest[1..]].concat(),
    );
}
