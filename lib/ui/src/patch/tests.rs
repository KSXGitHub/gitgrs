use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{fs, path::Path, thread, time::Duration};

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("one.txt", "one\ntwo\nthree\n", "Add the first file");
    fixture
}

/// Choose an item from the menu of something.
fn choose(stage: &mut Stage, of: &str, item: &str) {
    stage.secondary_click(of);
    stage.wait_for(item);
    stage.click(item);
}

/// Save to a directory, under the name that the dialog suggests.
fn save_to(stage: &mut Stage, directory: &Path) {
    stage.wait_for("File name");
    stage.click_right_of("Home");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write(&format!("{}/", directory.display()));
    stage.wait_until("the directory", |stage| {
        stage.shows("There is no directory in here") || stage.shows("Replace")
    });
    stage.click("Save");
    stage.wait_for("The patch is in");
}

/// Apply a patch to another copy of the repository.
fn applied(fixture: &Fixture, patch: &Path, command: &str) -> Fixture {
    let copy = Fixture::empty_directory();
    let source = fixture.path().display().to_string();
    copy.git(["clone", "--quiet", &source, "."]);
    for (key, value) in [("user.name", "B"), ("user.email", "b@example.com")] {
        copy.git(["config", key, value]);
    }
    copy.git([command, &patch.display().to_string()]);
    copy
}

#[test]
fn a_commit_becomes_a_patch_that_git_applies() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "--create", "topic"]);
    fixture.commit_file("one.txt", "one\n2\nthree\n", "Change a line: now");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Change a line: now");
    choose(&mut stage, "Change a line: now", "Create patch…");
    stage.wait_for("0001-Change-a-line-now.patch");
    stage.settled_picture("create-patch");
    let target = Fixture::empty_directory();
    save_to(&mut stage, target.path());
    stage.settled_picture("patch-saved");
    fixture.git(["switch", "--quiet", "main"]);
    let patch = target.join("0001-Change-a-line-now.patch");
    let copy = applied(&fixture, &patch, "am");
    assert_eq!(copy.git(["log", "-1", "--format=%s"]), "Change a line: now");
    assert_eq!(copy.read("one.txt"), b"one\n2\nthree\n");
}

#[test]
fn a_file_is_replaced_only_if_the_user_says_so() {
    let fixture = fixture();
    let target = Fixture::empty_directory();
    target.write("0001-Add-the-first-file.patch", "mine");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Add the first file");
    choose(&mut stage, "Add the first file", "Create patch…");
    stage.wait_for("File name");
    stage.click_right_of("Home");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write(&format!("{}/", target.path().display()));
    stage.wait_for("There is a file of this name already.");
    stage.settled_picture("replace-patch");
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(stage.shows("File name"), "Enter replaces nothing");
    assert_eq!(target.read("0001-Add-the-first-file.patch"), b"mine");
    stage.click("Replace");
    stage.wait_for("The patch is in");
    let patch = target.read("0001-Add-the-first-file.patch");
    assert!(patch.starts_with(b"From "));
}

#[test]
fn what_cannot_be_written_is_reported() {
    let fixture = fixture();
    let target = Fixture::empty_directory();
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Add the first file");
    choose(&mut stage, "Add the first file", "Create patch…");
    stage.wait_for("File name");
    stage.click_right_of("Home");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write(&format!("{}/", target.path().display()));
    stage.wait_for("There is no directory in here");
    fs::write(target.join("0001-Add-the-first-file.patch"), "new").expect("write a file");
    stage.click("Save");
    stage.wait_for("The patch could not be written");
    assert_eq!(target.read("0001-Add-the-first-file.patch"), b"new");
}

#[test]
fn changed_files_become_a_patch_that_git_applies() {
    let fixture = fixture();
    fixture.write(".gitattributes", "*.txt text eol=crlf\n");
    fixture.write("picture", b"\0old");
    fixture.commit("Add a picture");
    fixture.write("one.txt", "one\r\n2\r\nthree\r\n");
    fixture.write("picture", b"\0new");
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("picture");
    stage.click("Unstaged");
    choose(&mut stage, "Unstaged", "Create patch…");
    stage.wait_for("changes.patch");
    let target = Fixture::empty_directory();
    save_to(&mut stage, target.path());
    let patch = target.read("changes.patch");
    assert!(!patch.contains(&b'\r'), "git stores the lines without it");
    let copy = applied(&fixture, &target.join("changes.patch"), "apply");
    assert_eq!(copy.read("picture"), b"\0new");
    assert_eq!(copy.git(["show", ":one.txt"]), "one\ntwo\nthree");
    copy.git(["add", "one.txt"]);
    assert_eq!(copy.git(["show", ":one.txt"]), "one\n2\nthree");
}

/// Whether the dialog opens within the time that the job before it may take.
fn asks(stage: &mut Stage) -> bool {
    (0..50).any(|_| {
        thread::sleep(Duration::from_millis(4));
        stage.frame();
        stage.shows("File name")
    })
}

#[test]
fn a_merge_has_no_patch() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit_file("two.txt", "two\n", "Add the second file");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.git(["merge", "--quiet", "--no-ff", "-m", "Merge it", "side"]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Merge it");
    choose(&mut stage, "Merge it", "Create patch…");
    assert!(!asks(&mut stage), "a merge has two parents");
    stage.key(Modifiers::NONE, Key::Escape);
    choose(&mut stage, "Add the second file", "Create patch…");
    stage.wait_for("File name");
}

#[test]
fn a_file_needs_a_name_that_it_can_have() {
    let fixture = fixture();
    fs::create_dir(fixture.join("taken")).expect("make a directory");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Add the first file");
    for (name, problem) in [
        ("a/b", "The name of a file cannot hold a /."),
        ("taken", "There is a directory of this name."),
    ] {
        choose(&mut stage, "Add the first file", "Create patch…");
        stage.wait_for("File name");
        stage.key(Modifiers::COMMAND, Key::A);
        stage.write(name);
        stage.wait_for(problem);
        stage.key(Modifiers::NONE, Key::Enter);
        stage.click("Save");
        assert!(stage.shows("File name"), "nothing is saved as {name}");
        stage.click("Cancel");
    }
}

#[test]
fn a_patch_of_one_file_is_named_after_it() {
    let fixture = fixture();
    fixture.write("one.txt", "1\n");
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("one.txt");
    choose(&mut stage, "Unstaged", "Create patch…");
    stage.wait_for("one.txt.patch");
}

/// The filter of the first file takes as long as the test wants, and the second file is gone
/// by then.
#[test]
fn a_cancelled_patch_says_nothing() {
    let fixture = fixture();
    let gate = fixture.join(".git/gate");
    let clean = format!(
        "while test -e '{}'; do sleep 0.01; done; cat",
        gate.display(),
    );
    fixture.git(["config", "filter.slow.clean", &clean]);
    fixture.write(".git/info/attributes", "slow.txt filter=slow\n");
    for content in ["old", "new"] {
        for name in ["slow.txt", "torn.txt"] {
            fixture.write(name, content);
        }
        if content == "old" {
            fixture.commit("Add both");
        }
    }
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("torn.txt");
    stage.click("slow.txt");
    choose(&mut stage, "Unstaged", "Create patch…");
    stage.wait_for("File name");
    fs::remove_file(fixture.join("torn.txt")).expect("remove the file");
    fs::write(&gate, "").expect("close the gate");
    stage.click("Save");
    stage.wait_for("Writing");
    stage.click_last("Cancel");
    fs::remove_file(&gate).expect("let the job go on");
    stage.wait_until("the end of the job", |stage| !stage.shows("Writing"));
    assert!(!stage.shows("could not be written"));
    assert!(!fixture.join("changes.patch").exists());
}
