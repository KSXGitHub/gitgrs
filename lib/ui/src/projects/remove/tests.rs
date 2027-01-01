use super::delete_sources;
use crate::testing::Stage;
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use std::{fs, os::unix::fs::symlink};

/// Two repositories and what is beside them.
fn sources() -> Fixture {
    let fixture = Fixture::empty_directory();
    for name in ["one", "two"] {
        fixture.git(["init", "--quiet", name]);
    }
    fixture.write("other/file", "");
    fixture
}

fn listed(fixture: &Fixture) -> Stage {
    let mut stage = Stage::with_home();
    stage.add_project(&fixture.join("one"), 2);
    stage.add_project(&fixture.join("two"), 1);
    stage.wait_for("two");
    stage
}

fn delete(fixture: &Fixture, path: &str, home: &str) -> Result<(), String> {
    let (path, home) = (fixture.join(path), fixture.join(home));
    let result = delete_sources(&path, &home, &Cancel::default());
    result.map_err(|error| error.to_string())
}

#[test]
fn only_a_repository_is_deleted() {
    let fixture = sources();
    delete(&fixture, "one", "home").expect("delete a repository");
    delete(&fixture, "one", "home").expect("one that is gone is no failure");
    assert!(!fixture.join("one").exists());
    assert!(delete(&fixture, "other", "home").is_err());
    assert!(fixture.join("other/file").exists());
}

#[test]
fn a_repository_around_the_home_directory_stays() {
    let fixture = sources();
    fixture.write("one/home/me/file", "");
    symlink(fixture.join("one"), fixture.join("link")).expect("make a link");
    for (path, home) in [("one", "one"), ("one", "one/home/me"), ("link", "one/home")] {
        let error = delete(&fixture, path, home).expect_err("refuse");
        assert!(error.contains("home directory"), "{error}");
    }
    assert!(fixture.join("one/home/me/file").exists());
}

#[test]
fn a_link_is_deleted_without_what_it_points_at() {
    let fixture = sources();
    symlink(fixture.join("two"), fixture.join("link")).expect("make a link");
    symlink(fixture.join("other"), fixture.join("one/link")).expect("make a link");
    delete(&fixture, "link", "home").expect("delete the link");
    delete(&fixture, "one", "home").expect("delete the repository");
    assert!(!fixture.join("link").is_symlink());
    assert!(fixture.join("two/.git").exists() && fixture.join("other/file").exists());
}

#[test]
fn a_cancelled_deletion_leaves_the_git_directory() {
    let fixture = sources();
    let cancel = Cancel::default();
    cancel.cancel();
    assert!(delete_sources(&fixture.join("one"), &fixture.join("home"), &cancel).is_err());
    assert!(fixture.join("one/.git/HEAD").exists());
}

#[test]
fn the_rest_of_a_bare_repository_is_deleted_later() {
    let fixture = sources();
    fixture.git(["init", "--quiet", "--bare", "bare"]);
    let cancel = Cancel::default();
    cancel.cancel();
    let (path, home) = (fixture.join("bare"), fixture.join("home"));
    assert!(delete_sources(&path, &home, &cancel).is_err());
    delete(&fixture, "bare", "home").expect("delete the rest");
    assert!(!path.exists());
}

#[test]
fn sources_are_deleted_after_a_question() {
    let fixture = sources();
    let mut stage = listed(&fixture);
    stage.secondary_click("one");
    stage.wait_for("Delete Sources…");
    stage.settled_picture("project-menu");
    stage.click("Delete Sources…");
    stage.wait_for("Delete the sources of this project?");
    stage.settled_picture("delete-sources");
    stage.click("Cancel");
    assert!(fixture.join("one/.git").exists());
    stage.secondary_click("one");
    stage.wait_for("Delete Sources…");
    stage.click("Delete Sources…");
    stage.wait_for("Delete permanently");
    stage.click("Delete permanently");
    stage.wait_until("the row to go", |stage| {
        stage.files.projects.get().count() == 1
    });
    assert!(!fixture.join("one").exists() && fixture.join("two/.git").exists());
}

#[test]
fn what_cannot_be_deleted_stays_in_the_list() {
    let fixture = sources();
    fs::remove_dir_all(fixture.join("one/.git")).expect("delete the git directory");
    let mut stage = listed(&fixture);
    stage.secondary_click("one");
    stage.wait_for("Delete Sources…");
    stage.click("Delete Sources…");
    stage.wait_for("Delete permanently");
    stage.click("Delete permanently");
    stage.wait_for("Some sources are still there");
    stage.settled_picture("not-deleted");
    assert!(stage.shows("one") && fixture.join("one").exists());
}

#[test]
fn several_projects_are_removed_from_the_list_alone() {
    let fixture = sources();
    let mut stage = listed(&fixture);
    stage.click_select_button();
    stage.wait_for("0 selected");
    stage.click("one");
    stage.wait_for("1 selected");
    stage.settled_picture("selecting");
    stage.click("Select all");
    stage.wait_for("2 selected");
    stage.click("Remove from the list");
    stage.wait_for("There are no projects yet");
    assert!(fixture.join("one/.git").exists() && fixture.join("two/.git").exists());
}
