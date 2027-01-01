use super::{check_target, target};
use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
};

const ENTER: (Modifiers, Key) = (Modifiers::NONE, Key::Enter);

/// A repository to clone, in a directory of its own.
fn origin() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("one.txt", "one\n", "Add the first file");
    fixture
}

fn name(fixture: &Fixture) -> String {
    let name = fixture.path().file_name().expect("a directory has a name");
    name.to_string_lossy().into_owned()
}

/// Show the form with the URL of a repository in it.
fn asked(stage: &mut Stage, url: &str) {
    stage.frame();
    stage.click("Clone");
    stage.wait_for("Clone repository");
    stage.write(url);
}

#[test]
fn the_name_comes_from_the_url() {
    let target = |url: &str, is_bare| target(url, Path::new("/src"), is_bare);
    let path = |path: &str| Some(PathBuf::from(path));
    assert_eq!(target("https://host/a.git/ ", false), path("/src/a"));
    assert_eq!(target("me@host:a", true), path("/src/a.git"));
    assert_eq!(target("https://", false), None);
}

#[test]
fn a_directory_with_something_in_it_is_refused() {
    let fixture = Fixture::empty_directory();
    fs::create_dir(fixture.join("empty")).expect("make a directory");
    fixture.write("full/file", "");
    assert!(check_target(&fixture.join("empty")).is_ok());
    assert!(check_target(&fixture.join("missing")).is_ok());
    assert!(check_target(&fixture.join("full")).is_err());
    assert!(check_target(&fixture.join("full/file")).is_err());
}

#[test]
fn a_clone_is_listed_and_can_be_opened() {
    let origin = origin();
    let mut stage = Stage::with_home();
    asked(&mut stage, &origin.path().display().to_string());
    stage.wait_for(&format!("Clones to ~/{}", name(&origin)));
    stage.settled_picture("clone");
    stage.key(ENTER.0, ENTER.1);
    stage.wait_for("The clone is complete.");
    stage.settled_picture("cloned");
    let clone = stage.user_home().join(name(&origin));
    let log = origin.git_in(&clone, ["log", "--format=%s"]);
    assert_eq!(log, "Add the first file");
    assert_eq!(origin.git_in(&clone, ["status", "--short"]), "");
    let projects = stage.files.projects.get().by_recency();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].path.0, clone);
    stage.click("Open");
    stage.wait_for("Add the first file");
}

#[test]
fn a_bare_clone_goes_to_the_chosen_folder() {
    let origin = origin();
    let mut stage = Stage::with_home();
    fs::create_dir(stage.user_home().join("mirrors")).expect("make a directory");
    asked(&mut stage, &origin.path().display().to_string());
    stage.click("Bare repository, without a working directory");
    stage.click("Browse…");
    stage.wait_for("mirrors");
    stage.double_click("mirrors");
    stage.wait_for("There is no directory in here");
    stage.click("Choose");
    stage.wait_for(&format!("Clones to ~/mirrors/{}.git", name(&origin)));
    stage.click_last("Clone");
    stage.wait_for("The clone is complete.");
    let folder = stage.user_home().join("mirrors");
    let clone = folder.join(format!("{}.git", name(&origin)));
    let is_bare = origin.git_in(&clone, ["rev-parse", "--is-bare-repository"]);
    assert_eq!(is_bare, "true");
    let preferred = stage
        .files
        .preferences
        .get()
        .general
        .clone_directory
        .clone();
    assert_eq!(preferred.map(PathBuf::from), Some(folder));
}

/// Both dialogs have a field with the same id, and the cursor is in the one of the URL.
#[test]
fn what_is_typed_while_browsing_goes_behind_the_path() {
    let mut stage = Stage::with_home();
    fs::create_dir(stage.user_home().join("mirrors")).expect("make a directory");
    asked(&mut stage, "x");
    stage.click("Browse…");
    stage.wait_for("mirrors");
    stage.write("mir");
    let path = stage.user_home().join("mir").display().to_string();
    stage.wait_for(&path);
}

#[test]
fn a_form_with_a_mistake_stays() {
    let origin = origin();
    let mut stage = Stage::with_home();
    let taken = stage.user_home().join(name(&origin));
    fs::create_dir(&taken).expect("make a directory");
    fs::write(taken.join("file"), "").expect("write a file");
    asked(&mut stage, &origin.path().display().to_string());
    stage.key(ENTER.0, ENTER.1);
    stage.wait_for("it is there and not empty");
    stage.settled_picture("clone-refused");
    assert!(stage.shows("Remote URL"));
    assert_eq!(stage.files.projects.get().count(), 0);
}

#[test]
fn a_clone_needs_a_folder() {
    let mut stage = Stage::with_home();
    asked(&mut stage, "https://example.com/a.git");
    stage.click_last("~");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.key(Modifiers::NONE, Key::Backspace);
    stage.click_last("Clone");
    stage.finish_jobs();
    assert!(stage.shows("Clone repository"), "the form waits for it");
}

#[test]
fn a_failed_clone_leaves_nothing() {
    let mut stage = Stage::with_home();
    asked(&mut stage, "/nowhere/to/be/found");
    stage.key(ENTER.0, ENTER.1);
    stage.wait_for("Failed to clone repository");
    stage.settled_picture("clone-failed");
    assert!(!stage.user_home().join("found").exists());
    assert_eq!(stage.files.projects.get().count(), 0);
}

#[test]
fn a_cancelled_clone_leaves_nothing() {
    // It takes the connection and says nothing.
    let server = TcpListener::bind("127.0.0.1:0").expect("listen");
    let address = server.local_addr().expect("an address");
    let mut stage = Stage::with_home();
    asked(&mut stage, &format!("git://{address}/silent"));
    stage.key(ENTER.0, ENTER.1);
    stage.wait_for("Cloning to ~/silent");
    stage.click("Cancel");
    stage.wait_until("the clone to end", |stage| !stage.shows("Cloning to"));
    assert!(!stage.shows("Failed to clone repository"));
    assert!(!stage.user_home().join("silent").exists());
    assert_eq!(stage.files.projects.get().count(), 0);
}
