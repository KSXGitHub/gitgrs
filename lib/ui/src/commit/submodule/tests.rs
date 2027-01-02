use crate::{
    commit::tests::{opened, status, wait_for_status},
    env::WindowCommand,
};
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use gitgrs_settings::Activity;
use pretty_assertions::assert_eq;

/// Commit a file to the submodule.
fn commit_inside(fixture: &Fixture, content: &str, message: &str) -> String {
    let module = fixture.join("module");
    fixture.write("module/file", content);
    fixture.git_in(&module, ["add", "file"]);
    let identity = ["-c", "user.name=a", "-c", "user.email=a@b"];
    let commit = ["commit", "--quiet", "-m", message];
    fixture.git_in(&module, identity.into_iter().chain(commit));
    fixture.git_in(&module, ["rev-parse", "HEAD"])
}

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.git(["init", "--quiet", "module"]);
    commit_inside(&fixture, "1\n", "Begin the module");
    fixture.git(["submodule", "--quiet", "add", "./module", "module"]);
    fixture.commit("Add a submodule");
    fixture
}

#[test]
fn the_new_commits_of_a_submodule_are_listed_and_staged() {
    let fixture = fixture();
    let first = commit_inside(&fixture, "2\n", "Improve the module");
    let last = commit_inside(&fixture, "calibrated\n", "Finish the module");
    let mut stage = opened(&fixture);
    stage.click("module");
    stage.wait_for("Improve the module");
    stage.wait_for("calibrated");
    stage.picture("submodule");
    assert!(stage.shows(&format!("To {last}")));
    assert!(!stage.shows("Begin the module"));
    stage.double_click("Improve the module");
    let recorded = || fixture.git(["rev-parse", ":module"]);
    stage.wait_until("the first commit", |_| recorded() == first);
    stage.wait_until("the last commit alone", |stage| {
        stage.shows(&format!("From {first}"))
    });
    stage.click("Unstaged (1)");
    stage.key(Modifiers::COMMAND, Key::S);
    wait_for_status(&mut stage, &fixture, &["M  module"]);
    assert_eq!(recorded(), last);
}

#[test]
fn a_submodule_that_goes_back_says_so() {
    let fixture = fixture();
    commit_inside(&fixture, "calibrated\n", "Improve the module");
    fixture.commit("Move the submodule");
    fixture.git_in(&fixture.join("module"), ["checkout", "--quiet", "HEAD~1"]);
    let mut stage = opened(&fixture);
    stage.wait_for("The submodule goes back to an earlier commit");
    stage.wait_for("calibrated");
}

#[test]
fn a_dirty_submodule_shows_its_own_changes() {
    let fixture = fixture();
    fixture.write("module/file", "edited\n");
    let mut stage = opened(&fixture);
    assert_eq!(status(&fixture), [" M module"]);
    stage.click("module");
    stage.wait_for("edited");
    stage.picture("dirty-submodule");
    for text in ["Begin the module", "Its files have changes", "Staged (0)"] {
        assert!(stage.shows(text), "{text}");
    }
    stage.click("Open");
    let start = stage.commands.iter().find_map(|command| match command {
        WindowCommand::Open(start) => Some(start),
        _ => None,
    });
    let start = start.expect("another window");
    assert!(start.repository.as_ref().unwrap().ends_with("module"));
    assert_eq!(start.activity, Some(Activity::Commit));
}

/// The changes of the submodule may be nowhere else.
#[test]
fn a_submodule_among_the_discarded_files_stays_as_it_is() {
    let fixture = fixture();
    fixture.commit_file("note", "1\n", "Add a note");
    fixture.write("note", "2\n");
    let last = commit_inside(&fixture, "2\n", "Improve the module");
    let mut stage = opened(&fixture);
    stage.click("Unstaged (2)");
    stage.key(Modifiers::COMMAND, Key::D);
    let is_question = |text: &&str| text.contains("This cannot be undone.");
    stage.wait_until("the question", |stage| {
        stage.texts().iter().any(is_question)
    });
    let question = stage.texts().into_iter().find(is_question).unwrap();
    assert!(question.ends_with("\n\nnote"), "{question}");
    stage.click("Discard");
    wait_for_status(&mut stage, &fixture, &[" M module"]);
    let module = fixture.join("module");
    assert_eq!(fixture.git_in(&module, ["rev-parse", "HEAD"]), last);
    assert_eq!(fixture.read("note"), b"1\n");
}
