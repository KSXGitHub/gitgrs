use crate::Repository;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::fs;

/// A repository with the submodule `module`, whose only commit is returned as well.
fn with_submodule() -> (Fixture, Repository, String) {
    let fixture = Fixture::new();
    fixture.git(["init", "--quiet", "module"]);
    let module = fixture.join("module");
    fixture.write("module/file", "1");
    fixture.git_in(&module, ["add", "file"]);
    let identity = ["-c", "user.name=a", "-c", "user.email=a@b"];
    let commit = ["commit", "--quiet", "-m", "first"];
    fixture.git_in(&module, identity.into_iter().chain(commit));
    let commit = fixture.git_in(&module, ["rev-parse", "HEAD"]);
    fixture.git(["submodule", "--quiet", "add", "./module", "module"]);
    fixture.commit("Add a submodule");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    (fixture, repository, commit)
}

#[test]
fn a_submodule_is_listed_unless_it_is_hidden() {
    let (fixture, repository, _) = with_submodule();
    let submodules = repository.submodules().expect("read the submodules");
    let paths: Vec<_> = submodules.iter().map(|module| &module.path).collect();
    assert_eq!(paths, [&"module".into()]);
    assert!(submodules[0].url.ends_with(b"/module"), "{submodules:?}");
    fixture.git(["config", "submodule.module.gitgignore", "true"]);
    let repository = repository.reopen().expect("read the configuration");
    assert_eq!(repository.submodules().expect("read them again"), []);
}

#[test]
fn the_repository_of_a_submodule_has_its_commits() {
    let (fixture, repository, commit) = with_submodule();
    let open = |path: &str| {
        repository
            .open_submodule(&path.into())
            .expect("look for the submodule")
    };
    let module = open("module").expect("it is there");
    let head = module.resolve("HEAD".into()).expect("it has a commit");
    assert_eq!(head.to_string(), commit);
    assert!(open("other").is_none());
    fs::remove_dir_all(fixture.join("module")).expect("remove the submodule");
    assert!(open("module").is_none());
}
