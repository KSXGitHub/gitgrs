//! Names with a character that shows as nothing and turns around what follows it.

use super::{choose_in_sidebar, expand, fixture, in_sidebar, opened, wait_to_close};
use crate::{app::Start, testing::Stage};
use gitgrs_fixture::Fixture;

const BRANCH: &str = "to\u{202E}pic";
const SHOWN: &str = r"to\u{202e}pic";

/// A branch and a branch of a remote with such a name, both at the last commit of `feature`.
fn with_hidden() -> Fixture {
    let fixture = fixture();
    fixture.git(["branch", BRANCH, "feature"]);
    fixture.git(["config", "remote.origin.url", "/nowhere"]);
    let refspec = "+refs/heads/*:refs/remotes/origin/*";
    fixture.git(["config", "remote.origin.fetch", refspec]);
    let name = format!("refs/remotes/origin/{BRANCH}");
    fixture.git(["update-ref", &name, "feature"]);
    fixture
}

fn assert_spelled(stage: &Stage) {
    for text in stage.texts() {
        assert!(!text.contains('\u{202E}'), "{text:?}");
    }
}

#[test]
fn a_menu_spells_out_what_a_name_hides() {
    let fixture = with_hidden();
    let mut stage = opened(&fixture);
    stage.secondary_click_at(in_sidebar(&stage, SHOWN));
    stage.wait_for(&format!("Push “{SHOWN}”…"));
    assert_spelled(&stage);
    stage.key(egui::Modifiers::NONE, egui::Key::Escape);
    stage.frame();
    stage.secondary_click_at(in_sidebar(&stage, "main"));
    stage.wait_for("Merge into “main”");
    stage.click("Merge into “main”");
    stage.frame();
    stage.click_last(SHOWN);
    stage.wait_for(&format!("“{SHOWN}” is merged into “main”."));
    assert_spelled(&stage);
    let message = fixture.git(["log", "-1", "--format=%s"]);
    assert!(message.contains(BRANCH), "{message:?}");
}

#[test]
fn a_closed_field_spells_out_what_a_name_hides() {
    let fixture = with_hidden();
    let mut stage = opened(&fixture);
    choose_in_sidebar(&mut stage, SHOWN, "Set upstream branch…");
    let title = format!("Set upstream of “{SHOWN}”");
    stage.wait_for(&title);
    stage.click_last("None");
    stage.wait_for(&format!("origin/{SHOWN}"));
    stage.click_last(&format!("origin/{SHOWN}"));
    stage.wait_until("the list to close", |stage| {
        stage.find_all("None").is_empty()
    });
    assert!(stage.shows(&format!("origin/{SHOWN}")));
    assert_spelled(&stage);
    stage.click_last("Set upstream");
    wait_to_close(&mut stage, &title);
    let name = format!("refs/heads/{BRANCH}");
    let upstream = fixture.git(["for-each-ref", "--format=%(upstream)", &name]);
    assert_eq!(upstream, format!("refs/remotes/origin/{BRANCH}"));
}

#[test]
fn the_window_spells_out_paths_remotes_and_authors() {
    let fixture = Fixture::empty_directory();
    let directory = fixture.join("di\u{202E}r");
    fixture.git([
        "init".as_ref(),
        "--quiet".as_ref(),
        "--initial-branch=main".as_ref(),
        directory.as_os_str(),
    ]);
    let git = |arguments: &[&str]| {
        let output = fixture.try_git_in(&directory, arguments);
        assert!(output.status.success(), "{arguments:?} {output:?}");
    };
    git(&["config", "user.name", "A\u{202E}B"]);
    git(&["config", "user.email", "a\u{202E}b@example.com"]);
    git(&["commit", "--quiet", "--allow-empty", "--message=Begin"]);
    git(&["config", "remote.o\u{202E}r.url", "/nowhere"]);
    let mut stage = Stage::start(Start {
        repository: Some(directory),
        ..Start::default()
    });
    stage.wait_for(r"A\u{202e}B");
    assert!(stage.shows(r"di\u{202e}r"));
    expand(&mut stage, "Remotes");
    stage.wait_for(r"o\u{202e}r");
    assert_spelled(&stage);
    choose_in_sidebar(&mut stage, r"o\u{202e}r", r"Fetch from o\u{202e}r");
    stage.wait_for(r"Failed to fetch from o\u{202e}r");
    assert_spelled(&stage);
}
