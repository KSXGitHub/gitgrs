use super::{Reason, StartSelection, Workspace};
use crate::{Start, env::Effect, history::RowKey, repository::Opened, testing::Stage};
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use gitgrs_git::{RefName, Repository};
use gitgrs_settings::{Activity, DefaultSelection};
use pretty_assertions::assert_eq;
use std::{fs, os::unix::fs::chown, thread, time::Duration};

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
fn a_repository_that_is_made_again_at_the_same_place_is_watched_again() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Old history");
    let mut stage = Stage::open(&fixture);
    stage.wait_until("the repository to be watched", Stage::is_watching);
    stage.wait_for("Old history");
    fs::remove_dir_all(fixture.join(".git")).unwrap();
    stage.wait_until("the end of the watch", |stage| !stage.is_watching());
    fixture.git(["init", "--quiet"]);
    for (key, value) in [("user.name", "A"), ("user.email", "a@example.com")] {
        fixture.git(["config", key, value]);
    }
    fixture.commit("New history");
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("New history");
    stage.wait_until("the new repository to be watched", Stage::is_watching);
    fixture.commit("Later still");
    stage.wait_for("Later still");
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

/// The git directory of the copy names the original, in which the same file has other
/// changes.
#[test]
fn a_reload_leaves_the_original_of_a_copied_worktree_alone() {
    let fixture = Fixture::new();
    fixture.commit_file("a.txt", "one\n", "First");
    fixture.git(["worktree", "add", "--quiet", "original"]);
    fixture.write("copy/.git", fixture.read("original/.git"));
    fixture.write("original/a.txt", "precious\n");
    fixture.write("copy/a.txt", "scratch\n");
    let mut stage = Stage::start(Start {
        activity: Some(Activity::Commit),
        ..Start::on(fixture.join("copy"))
    });
    stage.wait_for("a.txt");
    stage.key(Modifiers::NONE, Key::F5);
    // What is on the screen can be older than what was read, so this waits for that.
    stage.finish_jobs();
    stage.frame();
    stage.finish_jobs();
    stage.click("a.txt");
    stage.wait_for("scratch");
    stage.key(Modifiers::COMMAND, Key::D);
    stage.wait_for("Discard");
    stage.click_last("Discard");
    // For a moment there is no file at the path of one that is replaced.
    let holds = |path: &str, text: &str| {
        let content = fs::read_to_string(fixture.join(path));
        content.is_ok_and(|content| content == text)
    };
    stage.wait_until("the discarded change", |_| {
        holds("copy/a.txt", "one\n") || holds("original/a.txt", "one\n")
    });
    assert_eq!(fixture.read("original/a.txt"), b"precious\n");
    let address = stage.app.repository();
    assert_eq!(address, Some(fixture.join("copy")));
}

#[test]
fn a_repository_of_another_user_says_why_its_remotes_are_missing() {
    const OTHER_USER: u32 = 1234;
    let notice = "This repository belongs to another user";
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Begin");
    stage.wait_for_rest();
    assert!(!stage.shows(notice));
    let given = [".git", "."].map(|path| chown(fixture.join(path), Some(OTHER_USER), None));
    if given.iter().any(Result::is_err) {
        // Only the administrator can give a file to somebody else.
        return;
    }
    let mut stage = Stage::open(&fixture);
    stage.wait_for(notice);
    let path = fixture.path().display();
    assert!(stage.shows(&format!("safe.directory '{path}'")));
    stage.picture("another-user");
}
