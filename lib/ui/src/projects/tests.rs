use crate::{Start, WindowCommand, env::Effect, testing::Stage};
use egui::{Key, Modifiers, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{fs, path::PathBuf};
use text_block_macros::text_block;

fn repository() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("one.txt", "one\n", "Add the first file");
    fixture
}

/// Some repositories in the list, the last one opened first.
fn listed(fixture: &Fixture, names: &[&str]) -> Stage {
    let mut stage = Stage::with_home();
    for (age, name) in (0..).zip(names) {
        stage.add_project(&fixture.join(name), 1_700_000_000 - age);
    }
    stage.frame();
    stage
}

fn paths(stage: &Stage) -> Vec<PathBuf> {
    let projects = stage.files.projects.get().by_recency().into_iter();
    projects.map(|project| project.path.into()).collect()
}

#[test]
fn projects_are_listed_with_their_branches() {
    let fixture = repository();
    fixture.git(["init", "--quiet", "--initial-branch=topic", "sub/newer"]);
    let mut stage = listed(&fixture, &["sub/newer", "missing", "."]);
    stage.wait_for("topic");
    stage.wait_for("main");
    stage.wait_for("Cannot be opened");
    stage.settled_picture("projects");
    assert!(stage.find("newer").top() < stage.find("missing").top());
    assert_eq!(paths(&stage).len(), 3, "a missing one stays");
}

#[test]
fn a_project_says_what_it_is() {
    let fixture = repository();
    let doap = |name: &str| {
        let body = text_block! {
            "<name>{}</name>"
            "<shortdesc>Look at one thing after another, and then at the rest of them as well"
            "while it lasts</shortdesc>"
            "<programming-language>Vala</programming-language>"
            "<programming-language>C</programming-language>"
        };
        let body = body.replace("{}", name);
        format!(r#"<Project xmlns="http://usefulinc.com/ns/doap#">{body}</Project>"#)
    };
    fixture.commit_file("sub/inner.doap", doap("Inner"), "Describe a part");
    fixture.commit_file("viewer.doap", doap("The Viewer"), "Describe the project");
    fixture.commit_file("viewer.doap2", "", "Add another file");
    let mut stage = listed(&fixture, &["."]);
    stage.wait_for("The Viewer");
    assert!(!stage.shows("Inner"));
    let name = stage.find("The Viewer");
    let description = stage.find("Look at one thing after another");
    assert!(name.right() < description.left());
    let (branch, vala) = (stage.find("main"), stage.find("Vala"));
    assert!((branch.center().y - vala.center().y).abs() < 2.0);
    assert!(vala.right() < stage.find("C").left());
    stage.settled_picture("project-described");
    // What is in the working tree does not count.
    fixture.write("viewer.doap", doap("Changed"));
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("The Viewer");
    fixture.commit_file("viewer.doap", "broken", "Break the description");
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_until("the name of the directory", |stage| {
        !stage.shows("The Viewer")
    });
    assert!(stage.shows("main"), "the branch does not depend on it");
}

#[test]
fn the_menu_of_a_project_begins_a_selection() {
    let fixture = repository();
    fixture.git(["init", "--quiet", "--initial-branch=topic", "sub/newer"]);
    let mut stage = listed(&fixture, &["sub/newer", "."]);
    stage.wait_for("main");
    stage.wait_for("topic");
    stage.secondary_click("topic");
    stage.click("Select");
    stage.wait_for("Remove from the list");
    stage.settled_picture("project-selected");
    stage.click("Remove from the list");
    stage.wait_until("one project", |stage| !stage.shows("topic"));
    assert_eq!(paths(&stage), [fixture.path()]);
}

#[test]
fn a_click_opens_a_project() {
    let fixture = repository();
    let mut stage = listed(&fixture, &["missing", "."]);
    stage.wait_for("main");
    stage.click("main");
    stage.wait_for("Add the first file");
    assert_eq!(paths(&stage)[0], fixture.path(), "it is the newest now");
    stage.key(Modifiers::ALT, Key::Num0);
    stage.wait_for("Projects");
    stage.click("missing");
    stage.wait_for("could not be opened");
    stage.settled_picture("missing-project");
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(!stage.shows("could not be opened"));
}

#[test]
fn typing_finds_projects_by_name_and_path() {
    let fixture = repository();
    fixture.git(["init", "--quiet", "work/Café"]);
    fixture.git(["init", "--quiet", "work/other"]);
    fixture.git(["init", "--quiet", "play/third"]);
    let mut stage = listed(&fixture, &["play/third", "work/Café", "work/other"]);
    stage.wait_for("third");
    stage.write("cafe");
    stage.frame();
    stage.settled_picture("project-search");
    assert!(stage.shows("Café") && !stage.shows("other") && !stage.shows("third"));
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(stage.shows("third"));
    stage.write("work/");
    stage.frame();
    assert!(stage.shows("other") && !stage.shows("third"));
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_until("the repository to open", |stage| {
        stage
            .commands
            .contains(&WindowCommand::SetTitle("other - gitgrs".to_owned()))
    });
    // Whoever comes back finds all of them.
    stage.key(Modifiers::ALT, Key::Num0);
    stage.wait_for("third");
}

#[test]
fn a_search_without_a_match_says_so() {
    let fixture = repository();
    let mut stage = listed(&fixture, &["."]);
    stage.key(Modifiers::COMMAND, Key::F);
    stage.write("no such project");
    stage.wait_for("No project has that");
}

#[test]
fn the_button_of_the_search_shows_and_hides_it() {
    let fixture = repository();
    let mut stage = listed(&fixture, &["."]);
    stage.wait_for("main");
    assert!(!stage.shows("Name or path"));
    stage.click_search_button();
    assert!(stage.shows("Name or path"));
    stage.write("no such project");
    stage.wait_for("No project has that");
    stage.click_search_button();
    assert!(stage.shows("main"), "{:#?}", stage.texts());
}

#[test]
fn a_project_opens_in_a_window_of_its_own() {
    let fixture = repository();
    let mut stage = listed(&fixture, &["."]);
    stage.wait_for("main");
    stage.secondary_click("main");
    stage.wait_for("Open in new window");
    stage.click("Open in new window");
    let expected = WindowCommand::Open(Start::on(fixture.join(".")));
    assert!(stage.commands.contains(&expected), "{:?}", stage.commands);
}

#[test]
fn a_repository_of_the_command_line_is_recorded() {
    let fixture = repository();
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Add the first file");
    assert_eq!(paths(&stage), [fixture.path()]);
    stage.wait_until("the list to be saved", |stage| stage.files.is_saved());
}

/// The user would otherwise work on the outer repository without noticing it.
#[test]
fn a_repository_that_is_gone_is_not_replaced_by_the_one_around_it() {
    let outer = repository();
    let inner = outer.join("inner");
    fs::create_dir(&inner).expect("make a directory");
    let mut stage = Stage::start(Start::default());
    stage.add_project(&inner, 1);
    stage.act(|env| env.emit(Effect::Open(inner.clone())));
    stage.wait_for("could not be opened");
    assert!(!stage.shows("Add the first file"));
    stage.act(|env| env.emit(Effect::OpenAround(inner.clone())));
    stage.wait_for("Add the first file");
}

#[test]
fn a_repository_of_the_command_line_that_is_none_is_reported() {
    let fixture = Fixture::empty_directory();
    let mut stage = Stage::open(&fixture);
    stage.wait_for("could not be opened");
    assert!(stage.shows("There are no projects yet"));
}

#[test]
fn an_empty_list_leads_to_projects() {
    let mut stage = Stage::with_home();
    let other = Fixture::empty_directory();
    for name in ["src/a", "src/b", "src/a/nested"] {
        other.git_in(&stage.user_home(), ["init", "--quiet", name]);
    }
    stage.wait_for("Enter your name and e-mail address");
    stage.settled_picture("no-projects");
    stage.click("Scan the home directory for repositories");
    stage.wait_for("2 repositories were found, 2 of them new.");
    stage.settled_picture("scanned");
    let home = stage.user_home();
    assert_eq!(paths(&stage), [home.join("src/a"), home.join("src/b")]);
}

#[test]
fn a_directory_is_added_or_becomes_a_repository() {
    let fixture = repository();
    let mut stage = Stage::with_home();
    fs::create_dir(stage.user_home().join("new")).expect("make a directory");
    let add = |stage: &mut Stage, text: &str| {
        stage.click("Add");
        stage.wait_for("Add repository");
        stage.key(Modifiers::COMMAND, Key::A);
        stage.write(text);
        stage.wait_until("the directory to be read", |stage| !stage.shows("Reading…"));
        stage.key(Modifiers::NONE, Key::Enter);
    };
    stage.frame();
    add(&mut stage, &fixture.path().display().to_string());
    stage.wait_for("main");
    assert_eq!(paths(&stage), [fixture.path()]);
    add(&mut stage, "~/new/one");
    stage.wait_for("There is no git repository in ~/new/one.");
    stage.settled_picture("create-repository");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("~/new/one");
    stage.wait_until("the project", |stage| paths(stage).len() == 2);
    let created = stage.user_home().join("new/one");
    let git = fixture.git_in(&created, ["rev-parse", "--is-bare-repository"]);
    assert_eq!(git, "false");
}

#[test]
fn a_directory_can_be_scanned() {
    let fixture = Fixture::empty_directory();
    for name in ["work/one", "work/two", "play/three"] {
        fixture.git(["init", "--quiet", name]);
    }
    let mut stage = listed(&fixture, &["work/one"]);
    fs::create_dir(fixture.join("empty")).expect("make a directory");
    for (directory, found) in [
        ("empty", "No repository was found."),
        ("play", "1 repository was found, 1 of them new."),
        ("work", "2 repositories were found, 1 of them new."),
    ] {
        stage.click("Add");
        stage.wait_for("Scan for all git repositories from this directory");
        stage.click("Scan for all git repositories from this directory");
        stage.click_last(&format!("{}/", stage.user_home().display()));
        stage.key(Modifiers::COMMAND, Key::A);
        stage.write(&format!("{}/{directory}/", fixture.path().display()));
        stage.wait_until("the directory to be read", |stage| !stage.shows("Reading…"));
        stage.key(Modifiers::NONE, Key::Enter);
        stage.wait_for(found);
    }
    assert_eq!(
        paths(&stage),
        ["work/one", "play/three", "work/two"].map(|name| fixture.join(name)),
    );
}

#[test]
fn a_reload_looks_at_the_projects_again() {
    let fixture = repository();
    let mut stage = listed(&fixture, &["."]);
    stage.wait_for("main");
    fixture.git(["switch", "--quiet", "--create", "topic"]);
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("topic");
}

#[test]
fn another_repository_opens_in_the_same_window() {
    let (one, two) = (repository(), Fixture::new());
    two.commit_file("two.txt", "", "Something else");
    let mut stage = Stage::open(&one);
    stage.wait_for("Add the first file");
    let open = |stage: &mut Stage, text: &str| {
        stage.key(Modifiers::COMMAND, Key::O);
        stage.wait_for("Open repository");
        stage.key(Modifiers::COMMAND, Key::A);
        stage.write(text);
        stage.wait_until("the directory to be read", |stage| !stage.shows("Reading…"));
        stage.key(Modifiers::NONE, Key::Enter);
    };
    fs::create_dir(one.join("empty")).expect("make a directory");
    let none = Fixture::empty_directory();
    open(&mut stage, &format!("{}/", none.path().display()));
    stage.wait_for("could not be opened");
    assert!(stage.shows("Add the first file"), "the repository stays");
    open(&mut stage, &format!("{}/", two.path().display()));
    stage.wait_for("Something else");
    assert!(!stage.shows("could not be opened"));
    stage.commands.clear();
    open(&mut stage, &format!("{}/.git", two.path().display()));
    stage.wait_for("Something else");
    assert_eq!(stage.commands, [], "nothing is opened twice");
}

#[test]
fn the_arrows_choose_among_what_a_search_finds() {
    let fixture = repository();
    let names = ["work/one", "work/two", "work/three", "work/four"];
    for name in names {
        fixture.git(["init", "--quiet", name]);
    }
    let mut stage = listed(&fixture, &names);
    stage.write("work/");
    stage.frame();
    // The search has chosen the first one, and the last one stays chosen.
    let row = |stage: &Stage, name: &str| {
        let beside = stage.find(name).right_center() + vec2(8.0, 0.0);
        stage.colour_at(beside)
    };
    assert_ne!(row(&stage, "one"), row(&stage, "two"));
    for _ in 0..4 {
        stage.key(Modifiers::NONE, Key::ArrowDown);
    }
    stage.key(Modifiers::NONE, Key::ArrowUp);
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_until("the third repository to open", |stage| {
        let title = WindowCommand::SetTitle("three - gitgrs".to_owned());
        stage.commands.contains(&title)
    });
}

#[test]
fn projects_are_checked_with_the_mouse_and_the_keyboard() {
    let fixture = repository();
    fixture.git(["init", "--quiet", "other"]);
    let mut stage = listed(&fixture, &["other", "."]);
    stage.click_select_button();
    stage.wait_for("0 selected");
    stage.click("other");
    stage.wait_for("1 selected");
    let check = stage.find("other").left_bottom() - vec2(22.0, 0.0);
    let checked = stage.colour_at(check);
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("0 selected");
    assert_ne!(stage.colour_at(check), checked);
    // Each click of two counts.
    stage.double_click("other");
    stage.frame();
    assert!(stage.shows("0 selected"));
}

#[test]
fn a_project_says_when_it_was_opened_if_it_ever_was() {
    let fixture = repository();
    fixture.git(["init", "--quiet", "never"]);
    let mut stage = listed(&fixture, &["."]);
    stage.add_project(&fixture.join("never"), 0);
    stage.wait_for("never");
    assert!(stage.find("2023").top() < stage.find("never").top());
    assert!(!stage.shows("1970"));
}

#[test]
fn a_user_without_a_name_is_told_until_there_is_one() {
    let mut stage = Stage::with_home();
    stage.wait_for("Git does not know who you are");
    let config = "[user]\n\tname = A U Thor\n\temail = author@example.com\n";
    fs::write(stage.user_home().join(".gitconfig"), config).expect("write the configuration");
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_until("the hint to go", |stage| !stage.shows("Git does not know"));
}
