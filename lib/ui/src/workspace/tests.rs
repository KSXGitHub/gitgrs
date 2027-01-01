use super::{Reason, StartSelection, Workspace};
use crate::{Start, env::Effect, history::RowKey, repository::Opened, testing::Stage};
use gitgrs_fixture::Fixture;
use gitgrs_git::{RefName, Repository};
use gitgrs_settings::{Activity, DefaultSelection};
use pretty_assertions::assert_eq;
use std::{thread, time::Duration};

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

#[test]
fn the_repository_is_read_when_the_window_gets_the_focus() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let mut stage = Stage::start(Start::default());
    let preferences = &stage.files.preferences;
    preferences.update(|preferences| preferences.interface.watch_repository = false);
    stage.act(|env| env.emit(Effect::Open(fixture.path().to_owned())));
    stage.wait_for("Begin");
    stage.screen.window.is_focused = false;
    stage.frame();
    fixture.git(["branch", "made-elsewhere"]);
    for _ in 0..20 {
        stage.frame();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!stage.shows("made-elsewhere"));
    stage.screen.window.is_focused = true;
    stage.wait_for("made-elsewhere");
}

#[test]
fn a_ref_is_found_by_the_names_that_git_takes() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    fixture.git(["update-ref", "refs/remotes/origin/trunk", "HEAD"]);
    let trunk = "refs/remotes/origin/trunk";
    fixture.git(["symbolic-ref", "refs/remotes/origin/HEAD", trunk]);
    let row = |name: &str| {
        let opened = Opened::read(Repository::open(fixture.path()).unwrap()).unwrap();
        let selection = StartSelection::Ref(name.into()).resolve(&opened);
        selection.row(&opened.snapshot, DefaultSelection::AllCommits)
    };
    let named = |name: &str| RowKey::Ref(RefName::new(name).unwrap());
    for name in ["HEAD", "main", "heads/main", "refs/heads/main"] {
        assert_eq!(row(name), named("refs/heads/main"), "{name}");
    }
    for name in ["origin", "origin/trunk"] {
        assert_eq!(row(name), named(trunk), "{name}");
    }
    assert_eq!(row("gone"), RowKey::AllCommits);
    fixture.git(["switch", "--quiet", "--detach"]);
    assert_eq!(row("HEAD"), RowKey::DetachedHead);
}
