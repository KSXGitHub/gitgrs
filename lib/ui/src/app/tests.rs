use crate::{
    Start, WindowCommand,
    notice::Notice,
    operation::{self, Outcome},
    testing::Stage,
};
use command_extra::CommandExtra;
use egui::{Event, Key, Memory, Modifiers, Rect, pos2};
use gitgrs_change::ChangeError;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{
    path::Path,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::channel,
    },
    thread,
    time::Duration,
};

fn opened(fixture: &Fixture) -> Stage {
    fixture.commit_file("one.txt", "one\n", "Begin");
    let mut stage = Stage::open(fixture);
    stage.wait_for("Begin");
    stage
}

fn choose(stage: &mut Stage, item: &str) {
    stage.key(Modifiers::NONE, Key::F10);
    stage.wait_for(item);
    stage.click(item);
}

#[test]
fn the_menu_of_a_repository_does_what_it_says() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::NONE, Key::F10);
    stage.wait_for("Open externally");
    stage.settled_picture("menu");
    stage.key(Modifiers::NONE, Key::F10);
    assert!(!stage.shows("Open externally"), "F10 closes the menu again");
    choose(&mut stage, "Open externally");
    assert_eq!(stage.opened_file(), Some(fixture.path()));
    fixture.commit_file("two.txt", "", "Go on");
    choose(&mut stage, "Reload");
    stage.wait_for("Go on");
    choose(&mut stage, "New window");
    assert!(
        stage
            .commands
            .contains(&WindowCommand::Open(Start::default())),
    );
}

#[test]
fn the_menu_shows_the_dialogs_as_well() {
    let fixture = Fixture::new();
    for (key, value) in [
        ("name", "Build"),
        ("available", "true"),
        ("command", "true"),
    ] {
        fixture.git(["config", &format!("gitg.actions.global.build.{key}"), value]);
    }
    let mut stage = opened(&fixture);
    for (item, text) in [
        ("Global actions", "Build"),
        ("Preferences", "Fill in the push dialog with a guess"),
        ("Author details", "E-mail"),
        ("Keyboard shortcuts", "Back to the projects"),
        ("About gitgrs", "Version"),
    ] {
        choose(&mut stage, item);
        stage.wait_for(text);
        stage.key(Modifiers::NONE, Key::Escape);
        stage.wait_until("no dialog", |stage| !stage.shows(text));
    }
}

#[test]
fn the_buttons_of_the_header_bar_do_what_the_keys_do() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    let [back, search, history, commit] = [28.0, 1073.0, 1120.0, 1163.0];
    let click = |stage: &mut Stage, left: f32| {
        stage.click_at(pos2(left, 28.0));
        stage.frame();
    };
    click(&mut stage, commit);
    assert!(!stage.shows("Begin"));
    click(&mut stage, history);
    assert!(stage.shows("Begin"));
    click(&mut stage, search);
    stage.wait_for("Subject, message, author or ID");
    stage.write("nothing like this");
    stage.wait_for("nothing like this");
    click(&mut stage, back);
    stage.wait_for("Projects");
    stage.wait_for("main");
    stage.click_at(pos2(1121.0, 28.0));
    stage.wait_for("Name or path");
    stage.write("elsewhere");
    stage.wait_until("no project", |stage| !stage.shows("main"));
}

#[test]
fn settings_that_cannot_be_saved_are_reported() {
    let mut stage = Stage::with_home();
    // No file can take the place of a directory with something in it.
    stage.home.write("preferences.toml/file", "");
    stage.files.preferences.update(|preferences| {
        preferences.diff.ignore_whitespace = true;
    });
    stage.wait_for("The settings could not be saved");
}

#[test]
fn a_bare_repository_opens_externally_as_well() {
    let fixture = Fixture::empty_directory();
    fixture.git(["init", "--quiet", "--bare", "."]);
    let mut stage = Stage::open(&fixture);
    stage.wait_until("the repository", |stage| {
        let mut commands = stage.commands.iter();
        commands.any(|command| matches!(command, WindowCommand::SetTitle(_)))
    });
    choose(&mut stage, "Open externally");
    assert_eq!(stage.opened_file(), Some(fixture.path() as &Path));
}

#[test]
fn keys_switch_between_the_screens() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::ALT, Key::Num2);
    assert!(!stage.shows("Begin"));
    stage.key(Modifiers::ALT, Key::Num1);
    assert!(stage.shows("Begin"));
    stage.key(Modifiers::ALT, Key::Num0);
    stage.wait_for("Projects");
    for (key, command) in [
        (Key::N, WindowCommand::Open(Start::default())),
        (Key::W, WindowCommand::Close),
        (Key::Q, WindowCommand::Quit),
    ] {
        stage.key(Modifiers::COMMAND, key);
        assert_eq!(stage.commands.last(), Some(&command));
    }
}

/// What Tab leads to, in that order.
fn walk_with_tab(stage: &mut Stage, steps: usize) -> Vec<Rect> {
    let mut passed = Vec::new();
    for _ in 0..steps {
        stage.key(Modifiers::NONE, Key::Tab);
        let focused = stage.context.memory(Memory::focused);
        let focused = focused.and_then(|id| stage.context.read_response(id));
        passed.extend(focused.map(|response| response.rect));
    }
    passed
}

#[test]
fn tab_passes_the_buttons_of_the_window_by() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    let passed = walk_with_tab(&mut stage, 5);
    let header = passed.iter().filter(|rect| rect.top() < 56.0);
    let header: Vec<_> = header.map(Rect::left).collect();
    assert!(header.len() == 5 && header.is_sorted(), "{header:?}");
    assert!(header.iter().all(|left| *left < 1230.0), "{header:?}");
}

#[test]
fn a_key_that_deletes_a_word_elsewhere_does_not_close_the_window_under_a_dialog() {
    let mut stage = Stage::start(Start::default());
    stage.key(Modifiers::COMMAND, Key::Questionmark);
    stage.wait_for("Keyboard shortcuts");
    stage.key(Modifiers::COMMAND, Key::W);
    assert!(!stage.commands.contains(&WindowCommand::Close));
}

#[test]
fn a_window_closes_once_a_change_has_been_taken_back() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    let is_taken_back = Arc::new(AtomicBool::new(false));
    let taken_back = Arc::clone(&is_taken_back);
    let (begin, begun) = channel();
    stage.act(|env| {
        operation::start("Changing files", env, move |cancel, _| {
            begin.send(()).expect("the test listens");
            while !cancel.is_cancelled() {
                thread::sleep(Duration::from_millis(1));
            }
            thread::sleep(Duration::from_millis(100));
            taken_back.store(true, Ordering::Relaxed);
            Ok(Outcome::default())
        });
    });
    begun.recv().expect("the job begins");
    stage.close();
    assert!(is_taken_back.load(Ordering::Relaxed));
}

#[test]
fn keys_show_one_dialog_at_a_time() {
    let mut stage = Stage::start(Start::default());
    stage.key(Modifiers::COMMAND, Key::Questionmark);
    stage.wait_for("Keyboard shortcuts");
    stage.settled_picture("shortcuts");
    stage.key(Modifiers::COMMAND, Key::Comma);
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(!stage.shows("Keyboard shortcuts") && !stage.shows("Preferences"));
}

#[test]
fn the_about_window_names_the_version_and_the_licences() {
    let mut stage = Stage::start(Start::default());
    choose(&mut stage, "About gitgrs");
    stage.wait_for("The MIT License");
    stage.settled_picture("about");
    assert!(stage.shows(concat!("Version ", env!("CARGO_PKG_VERSION"))));
    stage.click("https://github.com/KSXGitHub/gitgrs");
    let page = "https://github.com/KSXGitHub/gitgrs".to_owned();
    assert_eq!(stage.commands, [WindowCommand::OpenUri(page)]);
}

#[test]
fn a_missing_name_leads_to_the_author_details() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    let missing = gitgrs_git::MissingIdentity {
        role: gitgrs_git::Role::Committer,
        part: gitgrs_git::MissingPart::Name,
    };
    stage.act(move |env| {
        let failure = ChangeError::from(missing);
        env.report(Notice::error("Failed to merge", &failure));
    });
    stage.wait_for("Missing author details");
    stage.settled_picture("missing-author");
    assert!(stage.shows("The committer has no name"));
    stage.click("Author details…");
    stage.wait_for("Override global details");
}

/// A repository that nobody can read to the end, like one on a server that is gone.
fn endless() -> Fixture {
    let fixture = Fixture::new();
    std::fs::remove_file(fixture.join(".git/config")).expect("delete the configuration");
    let pipe = fixture.join(".git/config");
    let status = Command::new("mkfifo").with_arg(pipe).status();
    assert!(status.expect("run mkfifo").success());
    fixture
}

#[test]
fn a_repository_that_does_not_answer_holds_up_nothing() {
    // More than there are threads for the jobs that compute, on most computers.
    let others = [(); 7].map(|()| endless());
    let (endless, other) = (endless(), Fixture::new());
    other.commit_file("one.txt", "", "Begin");
    let mut stage = Stage::with_home();
    stage.add_project(endless.path(), 2);
    stage.add_project(other.path(), 1);
    for other in &others {
        stage.add_project(other.path(), 0);
    }
    stage.wait_for("main");
    stage.click(&endless.path().display().to_string());
    stage.wait_for("Opening /");
    stage.settled_picture("opening");
    stage.click("Cancel");
    stage.wait_for("main");
    stage.click("main");
    stage.wait_for("Begin");
}

#[test]
fn the_program_knows_which_repository_is_open() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    assert_eq!(stage.app.repository().as_deref(), Some(fixture.path()));
    stage.key(Modifiers::ALT, Key::Num0);
    stage.wait_for("Projects");
    assert_eq!(stage.app.repository(), None);
}

#[test]
fn what_went_wrong_outside_of_the_app_is_shown() {
    let mut stage = Stage::start(Start::default());
    stage
        .app
        .report("The link could not be opened", &"nobody answers");
    stage.frame();
    assert!(stage.shows("The link could not be opened"));
    assert!(stage.shows("Nobody answers"));
    let strip = [1000, 60];
    let error = stage.pixel(strip);
    stage.app.warn("A setting is unknown", &"it is ignored");
    stage.frame();
    assert!(stage.shows("It is ignored"));
    assert_ne!(stage.pixel(strip), error, "a warning has its own colour");
}

#[test]
fn the_font_is_asked_for_when_the_user_changes_it() {
    let mut stage = Stage::start(Start::default());
    let mut asked_for = |name: Option<&str>| {
        let name = name.map(ToOwned::to_owned);
        stage.files.preferences.update(move |preferences| {
            preferences.interface.monospace_font.clone_from(&name);
        });
        stage.commands.clear();
        stage.frame();
        stage.frame();
        stage.commands.clone()
    };
    assert_eq!(asked_for(None), []);
    assert_eq!(asked_for(Some("")), []);
    let font = |name: &str| WindowCommand::UseTextFont(Some(name.to_owned()));
    assert_eq!(asked_for(Some("Hack")), [font("Hack")]);
    assert_eq!(asked_for(Some("Mono")), [font("Mono")]);
    assert_eq!(asked_for(None), [WindowCommand::UseTextFont(None)]);
}

#[test]
fn nothing_fades_for_a_user_who_wants_no_motion() {
    let mut stage = Stage::start(Start::default());
    for reduces_motion in [false, true, false] {
        stage.screen.window.reduces_motion = reduces_motion;
        stage.frame();
        let time = stage.context.global_style().animation_time;
        assert_eq!(time == 0.0, reduces_motion);
    }
}

/// A maximised window ends where the screen ends.
#[test]
fn a_window_has_a_border_unless_it_is_maximised() {
    let mut stage = Stage::start(Start::default());
    let [edge, inside] = [[0, 300], [1, 300]];
    stage.frame();
    assert_ne!(stage.pixel(edge), stage.pixel(inside));
    stage.screen.window.is_maximized = true;
    stage.frame();
    assert_eq!(stage.pixel(edge), stage.pixel(inside));
}

#[test]
fn a_bare_repository_has_only_a_history() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let bare = Fixture::empty_directory();
    let source = fixture.path().display().to_string();
    bare.git(["clone", "--quiet", "--bare", &source, "."]);
    let button = [1150, 14];
    let between = [900, 14];
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Begin");
    assert_ne!(stage.pixel(button), stage.pixel(between));
    let mut stage = Stage::open_to_commit(&bare);
    stage.wait_for("Begin");
    stage.settled_picture("bare");
    assert_eq!(stage.pixel(button), stage.pixel(between));
    stage.key(Modifiers::ALT, Key::Num2);
    stage.frame();
    assert!(stage.shows("Begin"));
}

#[test]
fn an_earlier_notice_comes_back_when_the_last_one_is_closed() {
    let mut stage = Stage::start(Start::default());
    for title in ["First", "Second", "First"] {
        stage.app.report(title, &"no reason");
    }
    for title in ["First", "Second"] {
        stage.frame();
        assert!(stage.shows(title));
        stage.key(Modifiers::NONE, Key::Escape);
    }
    stage.frame();
    assert!(!stage.shows("First") && !stage.shows("Second"));
}

#[test]
fn a_tooltip_names_the_keys_that_do_the_same() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    for (left, hint) in [
        (28.0, "Projects (Alt+0)"),
        (1073.0, "Find (Ctrl+F)"),
        (1120.0, "History (Alt+1)"),
        (1163.0, "Commit (Alt+2)"),
    ] {
        stage.send(Event::PointerMoved(pos2(left, 28.0)));
        stage.wait_for(hint);
    }
}

#[test]
fn a_dialog_covers_the_tooltip_that_was_there() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    stage.send(Event::PointerMoved(pos2(1073.0, 28.0)));
    stage.wait_for("Find (Ctrl+F)");
    stage.key(Modifiers::COMMAND, Key::Comma);
    stage.wait_for("Preferences");
    for _ in 0..30 {
        stage.frame();
    }
    assert!(!stage.shows("Find (Ctrl+F)"));
}
