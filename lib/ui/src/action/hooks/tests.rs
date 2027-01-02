use super::Hooks;
use bstr::BString;
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use gitgrs_remote::{HookCall, HookRunner};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// The git directory that the call names does not say which files belong to it.
#[test]
fn a_hook_runs_among_the_files_of_a_repository_that_has_its_git_directory_elsewhere() {
    let store = Fixture::new();
    store.hook("pre-push", r#"basename "$(pwd -P)""#);
    let fixture = Fixture::empty_directory();
    let git_dir = store.join(".git");
    fixture.write("files/.git", format!("gitdir: {}\n", git_dir.display()));
    let directory = fixture.join("files");
    let repository = Repository::open(&directory).expect("open the repository");
    let hooks = Hooks {
        repository,
        cancel: Cancel::default(),
    };
    let call = HookCall {
        git_dir,
        directory,
        name: "pre-push",
        arguments: Vec::new(),
        input: BString::default(),
    };
    let outcome = hooks.run(&call).expect("run the hook");
    assert_eq!(outcome.output, "files\n");
}
