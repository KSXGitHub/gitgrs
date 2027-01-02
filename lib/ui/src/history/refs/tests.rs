use super::compare_all;
use crate::{Start, StartSelection, testing::Stage};
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use gitgrs_git::{Divergence, GitError, RefName, Repository};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, sync::mpsc::channel};

/// Select a row, take away what it stands for, and look at the list of commits.
fn lose(fixture: &Fixture, row: &str, command: &[&str]) {
    let mut stage = Stage::open(fixture);
    stage.wait_for("On main");
    stage.double_click("Stash");
    stage.wait_for("stash@{0}");
    stage.click(row);
    stage.wait_until("fewer commits", |stage| !stage.shows("On main"));
    fixture.git(command);
    stage.key(Modifiers::COMMAND, Key::R);
    stage.wait_for("On main");
    stage.wait_for("On side");
}

#[test]
fn every_commit_is_listed_once_the_selected_ref_is_gone() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit_file("side", "1", "On side");
    fixture.git(["branch", "gone"]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("file", "2", "On main");
    for name in ["old", "new"] {
        fixture.git(["switch", "--quiet", "side"]);
        fixture.write("file", name);
        fixture.git(["stash", "push", "--quiet"]);
        fixture.git(["switch", "--quiet", "main"]);
    }
    lose(&fixture, "gone", &["branch", "-D", "gone"]);
    lose(&fixture, "stash@{1}", &["stash", "drop", "stash@{1}"]);
}

#[test]
fn the_ref_of_the_command_line_is_scrolled_to() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    for number in 100..200 {
        fixture.git(["branch", &format!("branch-{number}")]);
    }
    let mut stage = Stage::start(Start {
        repository: Some(fixture.path().to_owned()),
        selection: StartSelection::Ref("branch-180".into()),
        ..Start::default()
    });
    stage.wait_for("Begin");
    let found = stage.find_all("branch-180").into_iter();
    let mut found = found.filter(|place| place.left() < 200.0);
    assert!(found.next().is_some(), "it is in the sidebar");
}

/// A commit between `broken` and its upstream is damaged.
#[test]
fn a_branch_that_cannot_be_compared_leaves_the_others_their_numbers() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    for name in ["broken", "whole"] {
        fixture.git(["switch", "--quiet", "--create", name, "--track", "main"]);
        fixture.commit(&format!("Damaged on {name}"));
        fixture.commit(&format!("Last on {name}"));
        fixture.git(["switch", "--quiet", "main"]);
    }
    let damaged = fixture.git(["rev-parse", "broken~1"]);
    let (directory, file) = damaged.split_at_checked(2).expect("an id");
    let object = fixture.join(".git/objects").join(directory).join(file);
    fs::remove_file(&object).expect("delete a commit");
    fs::write(object, "no commit").expect("damage a commit");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let snapshot = repository.refs().expect("read the refs");
    let (sender, compared) = channel();
    let emit = |(name, divergence): (RefName, Divergence)| {
        sender
            .send((name.to_string(), divergence))
            .expect("the other end is open");
    };
    let cancel = Cancel::default();
    compare_all(&repository, &snapshot, &cancel, emit).expect("go on to the end");
    let whole = Divergence {
        ahead: 2,
        behind: 0,
    };
    let compared: Vec<_> = compared.try_iter().collect();
    assert_eq!(compared, [("refs/heads/whole".to_owned(), whole)]);
    cancel.cancel();
    let result = compare_all(&repository, &snapshot, &cancel, |_| {});
    assert!(matches!(result, Err(GitError::Cancelled)));
}
