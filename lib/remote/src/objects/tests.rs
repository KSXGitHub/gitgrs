use super::{missing_objects, peel};
use crate::{Credentials, NoPrompt, Session};
use gitgrs_fixture::Fixture;
use gix::{ObjectId, objs::Kind};
use pretty_assertions::assert_eq;
use std::collections::BTreeSet;

/// A repository, and what this module and git find in it.
struct Scene {
    fixture: Fixture,
    repository: gix::Repository,
}

impl Scene {
    /// Three commits in a row, of which the last has the tree of the first, and a
    /// side branch that is merged.
    fn new() -> Self {
        let fixture = Fixture::new();
        fixture.commit_file("dir/one", "1", "one");
        fixture.commit_file("dir/sub/two", "2", "two");
        fixture.git(["rm", "--quiet", "dir/sub/two"]);
        fixture.commit("three");
        fixture.git(["checkout", "--quiet", "-b", "side", "main~1"]);
        fixture.commit_file("other", "1", "side");
        fixture.git(["merge", "--quiet", "--no-edit", "main"]);
        fixture.git(["tag", "-a", "-m", "inner", "inner", "main"]);
        fixture.git(["tag", "-a", "-m", "outer", "outer", "inner"]);
        let repository = gitgrs_git::Repository::open(fixture.path()).expect("a repository");
        Self {
            repository: repository.local(),
            fixture,
        }
    }

    fn id(&self, name: &str) -> ObjectId {
        let id = self.fixture.git(["rev-parse", name]);
        id.parse().expect("an id")
    }

    fn missing(&self, wanted: &[&str], known: &[&str]) -> Vec<ObjectId> {
        let ids = |names: &[&str]| names.iter().map(|name| self.id(name)).collect::<Vec<_>>();
        let session = Session::new(Credentials::new(NoPrompt));
        let selection = missing_objects(&self.repository, &ids(wanted), &ids(known), &session)
            .expect("select the objects");
        let length = selection.len();
        let ids = selection.into_ids().collect::<Vec<_>>();
        assert_eq!(ids.len(), length);
        ids
    }

    /// What `git rev-list` finds, which also leaves out the files of the commits
    /// that are not new.
    fn by_git(&self, wanted: &[&str], known: &[&str]) -> BTreeSet<ObjectId> {
        let arguments = [&["rev-list", "--objects"], wanted, &["--not"], known].concat();
        let lines = self.fixture.git(arguments);
        let ids = lines.lines().filter_map(|line| line.split(' ').next());
        ids.map(str::parse).map(|id| id.expect("an id")).collect()
    }
}

#[test]
fn what_is_selected_is_what_git_selects() {
    let scene = Scene::new();
    let cases: [(&[&str], &[&str]); 7] = [
        (&["side"], &[]),
        (&["side"], &["main"]),
        (&["main"], &["main~1"]),
        (&["outer"], &[]),
        (&["outer"], &["main"]),
        (&["side", "main"], &["side~1", "main~2"]),
        (&["main"], &["main"]),
    ];
    for (wanted, known) in cases {
        let found = scene.missing(wanted, known);
        let unique = found.iter().copied().collect::<BTreeSet<_>>();
        assert_eq!(unique.len(), found.len(), "no object is sent twice");
        assert_eq!(unique, scene.by_git(wanted, known), "{wanted:?} {known:?}");
    }
}

#[test]
fn a_tree_or_a_blob_can_be_wanted_and_known() {
    let scene = Scene::new();
    let tree = scene.id("main~1^{tree}");
    let found = scene.missing(&["main~1^{tree}"], &[]);
    assert_eq!(found.len(), 5);
    assert_eq!(found.first(), Some(&tree));
    assert_eq!(scene.missing(&["main:dir/one"], &[]).len(), 1);
    assert!(
        scene
            .missing(&["main:dir/one"], &["main^{tree}"])
            .is_empty(),
    );
    assert!(
        scene
            .missing(&["main:dir/one"], &["main:dir/one"])
            .is_empty(),
    );
}

#[test]
fn what_the_other_side_has_and_this_one_does_not_is_ignored() {
    let scene = Scene::new();
    let session = Session::new(Credentials::new(NoPrompt));
    let unknown = ObjectId::from_hex(&[b'1'; 40]).expect("an id");
    let wanted = [scene.id("main")];
    let selection = missing_objects(&scene.repository, &wanted, &[unknown], &session);
    let selection = selection.expect("select the objects");
    assert_eq!(selection.commits().len(), 3);
}

/// The commit of a submodule is an entry of a tree that points at nothing here.
#[test]
fn the_commit_of_a_submodule_is_left_out() {
    let scene = Scene::new();
    let commit = "1".repeat(40);
    let entry = format!("160000,{commit},module");
    let arguments = ["update-index", "--add", "--cacheinfo", &entry];
    scene.fixture.git(arguments);
    scene
        .fixture
        .git(["commit", "--quiet", "-m", "with a submodule"]);
    let found = scene.missing(&["side"], &["side~1"]);
    assert_eq!(found, [scene.id("side"), scene.id("side^{tree}")]);
}

#[test]
fn a_tag_is_followed_to_what_it_is_about() {
    let scene = Scene::new();
    let (tags, kind, target) = peel(&scene.repository, scene.id("outer")).expect("a tag");
    assert_eq!(tags, [scene.id("outer"), scene.id("inner")]);
    assert_eq!((kind, target), (Kind::Commit, scene.id("main")));
    let blob = scene.id("main:dir/one");
    let peeled = peel(&scene.repository, blob).expect("a blob");
    assert_eq!(peeled, (Vec::new(), Kind::Blob, blob));
}
