use super::{Reason, StartSelection, Workspace};
use crate::{Start, repository::Opened, testing::Stage};
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use gitgrs_settings::Activity;
use pretty_assertions::assert_eq;

#[test]
fn what_another_program_does_is_shown() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Begin");
    stage.wait_until("the repository to be watched", Stage::is_watching);
    fixture.git(["branch", "made-elsewhere"]);
    stage.wait_for("made-elsewhere");
    fixture.commit_file("file", "2", "Go on");
    stage.wait_for("Go on");
}

#[test]
fn reading_the_repository_ends_even_if_changes_do_not() {
    let fixture = Fixture::new();
    let opened = || Opened::read(Repository::open(fixture.path()).unwrap()).unwrap();
    let mut stage = Stage::open(&fixture);
    stage.act(|env| {
        let mut workspace = Workspace::new(
            opened(),
            Activity::History,
            &StartSelection::AllCommits,
            env,
        );
        workspace.refresh(env);
        let first = workspace
            .refresh
            .as_ref()
            .unwrap()
            .job
            .cancel_token()
            .clone();
        workspace.read_again(env, Reason::Noticed);
        assert!(!first.is_cancelled());
        let waiting = workspace.refresh.as_ref().and_then(|refresh| refresh.next);
        assert_eq!(waiting, Some(Reason::Noticed));
    });
}

#[test]
fn a_ref_that_is_not_there_is_named() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let start = |name: &str| Start {
        repository: Some(fixture.path().to_owned()),
        selection: StartSelection::Ref(name.into()),
        ..Start::default()
    };
    let mut stage = Stage::start(start("gone"));
    stage.wait_for("There is no ref called gone");
    assert!(stage.shows("All commits are shown instead"));
    stage.wait_for("Begin");
    let mut stage = Stage::start(start("main"));
    stage.wait_for("Begin");
    assert!(!stage.shows("There is no ref"));
}
