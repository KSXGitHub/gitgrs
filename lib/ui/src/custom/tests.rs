use super::{Subject, key_named};
use crate::{repository::Opened, testing::Stage};
use egui::{Key, Modifiers};
use gitgrs_custom_action::Values;
use gitgrs_fixture::Fixture;
use gitgrs_git::{RefName, Repository};
use pretty_assertions::assert_eq;
use std::{
    fs, thread,
    time::{Duration, Instant},
};

/// A repository with actions in its configuration.
fn repository(config: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("one.txt", "one\n", "Add the first file");
    // The name of the current branch is in the header bar too.
    fixture.git(["branch", "topic"]);
    fixture.write(".git/actions", config);
    fixture.git(["config", "include.path", "actions"]);
    fixture
}

fn action(scope: &str, name: &str, keys: &str) -> String {
    let id = name.to_lowercase();
    format!("[gitg.actions.{scope} \"{id}\"]\nname = {name}\navailable = true\n{keys}\n")
}

fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("Add the first file");
    stage
}

/// Choose an item from the menu of the branch or the commit.
fn choose(stage: &mut Stage, of: &str, item: &str) {
    stage.secondary_click(of);
    stage.wait_for(item);
    stage.click(item);
}

#[test]
fn a_menu_has_the_actions_that_are_possible() {
    let fixture = repository(
        &[
            action("reference", "Plain", "command = true"),
            action("reference", "Grouped", "command = true\ngroup = My group"),
            action("reference", "Hidden", "command = true\navailable = false"),
            action(
                "reference",
                "Checked",
                "command = true\navailable = test $shortname = topic",
            ),
            action(
                "reference",
                "Refused",
                "command = true\navailable = test $shortname = other",
            ),
            action("reference", "Pale", "command = touch pale\nenabled = false"),
            action("commits", "Elsewhere", "command = true"),
        ]
        .concat(),
    );
    let mut stage = opened(&fixture);
    stage.secondary_click("topic");
    stage.wait_for("Plain");
    stage.wait_until("the checks", |stage| {
        stage.shows("Checked") && !stage.shows("Refused")
    });
    stage.settled_picture("custom-menu");
    assert!(!stage.shows("Hidden") && !stage.shows("Elsewhere") && !stage.shows("Grouped"));
    stage.click("My group");
    stage.wait_for("Grouped");
    stage.click("Pale");
    stage.frame();
    assert!(!fixture.join("pale").exists());
}

#[test]
fn an_action_gets_the_values_and_shows_its_output() {
    let config = action(
        "commits",
        "Describe",
        "command = \"sh -c 'echo \\\"<$sha>\\\"; git log -1 --format=%s $sha'\"\n\
         show-output = true\ndialog-title = Details\ndialog-label = It says:",
    );
    let fixture = repository(&config);
    let mut stage = opened(&fixture);
    choose(&mut stage, "Add the first file", "Describe");
    stage.wait_for("It says:");
    let commit = fixture.git(["rev-parse", "HEAD"]);
    stage.wait_for(&format!("<{commit}>"));
    stage.settled_picture("custom-output");
    assert!(stage.shows("Details"));
}

#[test]
fn a_failure_is_shown_as_the_configuration_says() {
    let fixture = repository(
        &[
            action(
                "reference",
                "Loud",
                r#"command = "sh -c 'echo oops >&2; exit 3'""#,
            ),
            action("reference", "Quiet", "command = false\nshow-error = false"),
            action("reference", "Missing", "command = /no/such/program"),
            action(
                "reference",
                "Unchecked",
                "command = true\nenabled = /no/such/check",
            ),
        ]
        .concat(),
    );
    let mut stage = opened(&fixture);
    choose(&mut stage, "topic", "Loud");
    stage.wait_for("“Loud” failed (exit status: 3). Results:");
    stage.wait_for("oops");
    stage.click_last("Close");
    stage.wait_until("the check", |stage| !stage.shows("oops"));
    choose(&mut stage, "topic", "Quiet");
    stage.wait_for("“Quiet” failed");
    choose(&mut stage, "topic", "Missing");
    stage.wait_for("“Missing” could not be run");
    assert!(stage.shows("The check of “Unchecked” could not be run"));
}

#[test]
fn an_input_is_asked_for_and_remembered() {
    let config = action(
        "reference",
        "Note",
        "command = \"sh -c 'echo $input >>notes'\"\ninput-title = Your note\n\
         input-label = Text:\ninput-yes = Write\ninput-history = true",
    );
    let fixture = repository(&config);
    let mut stage = opened(&fixture);
    let enter = |stage: &mut Stage, text: &str| {
        choose(stage, "topic", "Note");
        stage.wait_for("Your note");
        assert!(!stage.shows("first; note"), "nothing is typed yet");
        stage.write(text);
    };
    enter(&mut stage, "first; note");
    stage.settled_picture("custom-input");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Done.");
    stage.click("Close");
    enter(&mut stage, "second");
    stage.click("Write");
    stage.wait_until("the command", |_| fixture.join("notes").exists());
    stage.wait_until("both notes", |_| {
        fixture.read("notes") == b"first; note\nsecond\n"
    });
    let kept = stage.files.inputs.get();
    assert_eq!(kept.of("reference.note"), ["first; note", "second"]);
    stage.wait_for("Done.");
    stage.click("Close");
    enter(&mut stage, "fi");
    stage.wait_for("first; note");
    stage.key(Modifiers::NONE, Key::ArrowUp);
    assert!(stage.shows("second") && !stage.shows("first; note"));
    stage.key(Modifiers::NONE, Key::ArrowUp);
    assert!(stage.shows("first; note") && !stage.shows("second"));
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.wait_until("the draft", |stage| stage.texts().contains(&"fi"));
    stage.click("first; note");
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(!stage.shows("Your note"));
    assert_eq!(fixture.read("notes"), b"first; note\nsecond\n");
}

#[test]
fn an_input_can_be_kept_in_a_file() {
    let config = action(
        "reference",
        "Note",
        "command = true $input\ninput-history = .git/notes",
    );
    let fixture = repository(&config);
    fixture.write(".git/notes", "earlier\n");
    let mut stage = opened(&fixture);
    choose(&mut stage, "topic", "Note");
    stage.wait_for("Value:");
    stage.key(Modifiers::NONE, Key::ArrowUp);
    stage.wait_for("earlier");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("new");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_until("the file", |_| {
        fixture.read(".git/notes") == b"earlier\nnew\n"
    });
}

#[test]
fn a_question_comes_before_the_command() {
    let config = action(
        "reference",
        "Risky",
        "command = touch done $question\nquestion-title = Careful\n\
         question-message = Touch the file?\nquestion-yes = Touch it\nquestion-no = Leave it\n\
         question-level = warning",
    );
    let fixture = repository(&config);
    let mut stage = opened(&fixture);
    choose(&mut stage, "topic", "Risky");
    stage.wait_for("Touch the file?");
    assert!(stage.shows("Careful"));
    stage.settled_picture("custom-question");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.click("Leave it");
    assert!(!stage.shows("Careful") && !fixture.join("done").exists());
    choose(&mut stage, "topic", "Risky");
    stage.wait_for("Touch it");
    stage.click("Touch it");
    stage.wait_for("Done.");
    assert!(fixture.join("done").exists());
}

/// It may be an editor that holds unsaved work.
#[test]
fn a_program_goes_on_when_the_window_closes() {
    let fixture = repository(&action(
        "reference",
        "Edit",
        r#"command = "sh -c 'touch began; until test -e go; do sleep 0.01; done; touch ended'""#,
    ));
    let mut stage = opened(&fixture);
    choose(&mut stage, "topic", "Edit");
    stage.wait_until("the program", |_| fixture.join("began").exists());
    stage.close();
    fixture.write("go", "");
    let start = Instant::now();
    while !fixture.join("ended").exists() {
        assert!(start.elapsed() < Duration::from_secs(10), "it was ended");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn keys_run_an_action_if_its_check_allows_it() {
    let fixture = repository(
        &[
            action(
                "global",
                "Mark",
                "command = touch marked\nshortcut = <Ctrl><Shift>M",
            ),
            action(
                "commits",
                "Keep",
                "command = touch kept-$sha\nshortcut = F7",
            ),
            action(
                "reference",
                "Never",
                "command = touch never\nenabled = false\nshortcut = F8",
            ),
        ]
        .concat(),
    );
    let commit = fixture.git(["rev-parse", "HEAD"]);
    let mut stage = opened(&fixture);
    stage.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::M);
    stage.wait_until("the command", |_| fixture.join("marked").exists());
    stage.key(Modifiers::NONE, Key::F7);
    let kept = fixture.join(format!("kept-{commit}"));
    stage.wait_until("the command", |_| kept.exists());
    stage.key(Modifiers::NONE, Key::F8);
    stage.wait_for("“Never” is not possible now");
    assert!(!fixture.join("never").exists());
}

#[test]
fn the_same_key_with_others_held_down_is_another_one() {
    let keys = [("Plain", "F7"), ("Alt", "<Alt>F7"), ("Shift", "<Shift>F8")];
    let actions = keys.map(|(name, keys)| {
        let keys = format!("command = touch {name}\nshortcut = {keys}");
        action("global", name, &keys)
    });
    let fixture = repository(&actions.concat());
    let mut stage = opened(&fixture);
    // Nothing is for this one.
    stage.key(Modifiers::NONE, Key::F8);
    for (modifiers, key, name) in [
        (Modifiers::ALT, Key::F7, "Alt"),
        (Modifiers::NONE, Key::F7, "Plain"),
    ] {
        stage.key(modifiers, key);
        stage.wait_until(name, |_| fixture.join(name).exists());
    }
    stage.finish_jobs();
    assert!(!fixture.join("Shift").exists());
    stage.key(Modifiers::SHIFT, Key::F8);
    stage.wait_until("the last one", |_| fixture.join("Shift").exists());
}

#[test]
fn keys_in_a_field_run_no_action() {
    let fixture = repository(&action(
        "global",
        "Mark",
        "command = touch marked\nshortcut = F7",
    ));
    let mut stage = opened(&fixture);
    stage.key(Modifiers::COMMAND, Key::F);
    stage.write("first");
    stage.key(Modifiers::NONE, Key::F7);
    for _ in 0..20 {
        stage.frame();
    }
    assert!(!stage.shows("Mark") && !fixture.join("marked").exists());
}

#[test]
fn a_menu_checks_again_whenever_it_opens() {
    let fixture = repository(&action(
        "reference",
        "Ready",
        "command = true\navailable = test -e ready",
    ));
    let mut stage = opened(&fixture);
    stage.secondary_click("topic");
    stage.wait_until("the check", |stage| !stage.shows("Ready"));
    stage.key(Modifiers::NONE, Key::Escape);
    stage.frame();
    fixture.write("ready", "");
    stage.secondary_click("topic");
    stage.wait_for("Ready");
    for _ in 0..50 {
        stage.frame();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(stage.shows("Ready"));
}

#[test]
fn global_actions_are_in_a_dialog_of_their_own() {
    let fixture = repository(
        &[
            action(
                "global",
                "Show",
                "command = true\ndescription = Shows something",
            ),
            action("global", "Hidden", "command = true\navailable = false"),
        ]
        .concat(),
    );
    let mut stage = opened(&fixture);
    stage.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::A);
    stage.wait_for("Global actions");
    stage.wait_for("Show");
    stage.settled_picture("global-actions");
    assert!(!stage.shows("Hidden"));
    stage.click("Show");
    stage.wait_for("Done.");
    stage.key(Modifiers::NONE, Key::F10);
    stage.wait_for("Global actions");
}

#[test]
fn a_repository_without_actions_has_no_menu_for_them() {
    let fixture = repository("");
    let mut stage = opened(&fixture);
    stage.key(Modifiers::NONE, Key::F10);
    stage.wait_for("Reload");
    assert!(!stage.shows("Global actions"));
}

#[test]
fn a_broken_action_is_named() {
    let fixture = repository(&action("global", "Broken", "command = echo 'a"));
    let mut stage = opened(&fixture);
    stage.wait_for("The custom action “Broken” is left out");
}

#[test]
fn a_menu_is_open_while_its_checks_run() {
    let fixture = repository(&action(
        "reference",
        "Slow",
        "command = touch ran\navailable = \"sh -c 'while ! test -e go; do sleep 0.01; done'\"",
    ));
    let mut stage = opened(&fixture);
    stage.secondary_click("topic");
    stage.wait_for("Slow");
    stage.click("Slow");
    assert!(!stage.shows("“Slow”") && !fixture.join("ran").exists());
    fs::write(fixture.join("go"), "").expect("write a file");
    for _ in 0..200 {
        choose(&mut stage, "topic", "Slow");
        if fixture.join("ran").exists() {
            return;
        }
    }
    panic!("the action can never be chosen");
}

#[test]
fn keys_have_the_names_of_the_desktop() {
    for (name, expected) in [
        ("E", Key::E),
        ("e", Key::E),
        ("F12", Key::F12),
        ("Return", Key::Enter),
        ("Page_Up", Key::PageUp),
        ("Delete", Key::Delete),
        ("space", Key::Space),
        ("plus", Key::Plus),
        ("Left", Key::ArrowLeft),
        ("5", Key::Num5),
    ] {
        assert_eq!(key_named(name), Some(expected), "{name}");
    }
    assert_eq!(key_named("NoSuchKey"), None);
}

/// A command such as `git push --delete $remote_name $remote_branch` is about the server.
#[test]
fn an_action_gets_the_name_that_a_branch_has_on_the_remote() {
    let fixture = repository("");
    fixture.git(["config", "remote.origin.url", "/nowhere"]);
    for refspec in [
        "+refs/heads/team/*:refs/remotes/origin/*",
        "+refs/pull/*/head:refs/remotes/pull/*",
    ] {
        fixture.git(["config", "--add", "remote.origin.fetch", refspec]);
    }
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let opened = Opened::read(repository).expect("read the refs");
    for (short, expected) in [
        ("origin/topic", Some("team/topic")),
        ("pull/1", Some("refs/pull/1/head")),
        ("svn/trunk", None),
    ] {
        let name = RefName::new(format!("refs/remotes/{short}")).expect("a valid name");
        let expected = expected.map(|branch| ("origin".into(), branch.into()));
        let expected = Values::of_ref(&name, expected);
        assert_eq!(Subject::Ref(name).values(&opened), expected);
    }
}
