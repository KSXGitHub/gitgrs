use super::CustomActions;
use crate::{Check, InputHistory, Level, Template};
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use pretty_assertions::assert_eq;

fn read(config: &str) -> CustomActions {
    let fixture = Fixture::new();
    fixture.write("actions", config);
    fixture.git(["config", "include.path", "../actions"]);
    let repository = Repository::open(fixture.path()).expect("open the repository");
    CustomActions::read(&repository)
}

#[test]
fn an_action_has_defaults() {
    let actions = read(
        "[gitg.actions.global \"a\"]\n\tname = First\n\tcommand = true\n\
         [gitg.actions.reference \"b\"]\n\tcommand = true\n",
    );
    assert!(actions.reference.is_empty(), "one without a name");
    let [action] = actions.global.as_slice() else {
        panic!("{actions:?}");
    };
    assert_eq!(
        (action.id.as_str(), action.item.name.as_str()),
        ("a", "First"),
    );
    assert_eq!(action.available, Check::Known(false));
    assert_eq!(action.enabled, Check::Known(true));
    assert!(!action.report.shows_output && action.report.shows_error);
    assert_eq!(action.report.title, "Output");
    assert_eq!(action.report.label, "Results:");
    assert_eq!(action.input.confirm, "Ok");
    assert_eq!(action.input.history, InputHistory::Forgotten);
    assert_eq!(action.question.level, Level::Question);
}

#[test]
fn every_key_is_read() {
    let actions = read(
        "[gitg.actions.commits \"a\"]\n\
         name = First\ndescription = Says more\ngroup = Mine\ncommand = log $sha\n\
         shortcut = <Ctrl>E\navailable = yes\nenabled = test -f x\n\
         show-output = true\nshow-error = false\ndialog-title = T\ndialog-label = L\n\
         input-title = IT\ninput-label = IL\ninput-yes = IY\ninput-no = IN\n\
         input-text = IX\ninput-placeholder = IP\ninput-force-show-placeholder = true\n\
         input-history = ~/inputs\n\
         question-title = QT\nquestion-message = QM\nquestion-yes = QY\nquestion-no = QN\n\
         question-level = Warning\n",
    );
    let action = &actions.commits[0];
    assert_eq!(action.item.description, "Says more");
    assert_eq!(action.item.group.as_deref(), Some("Mine"));
    assert_eq!(action.command, Template::parse("log $sha").unwrap());
    assert!(
        action
            .item
            .accelerator
            .as_ref()
            .is_some_and(|keys| keys.control),
    );
    assert_eq!(action.available, Check::Known(true));
    let enabled = Template::parse("test -f x").unwrap();
    assert_eq!(action.enabled, Check::Command(enabled));
    let report = &action.report;
    assert!(report.shows_output && !report.shows_error);
    assert_eq!([&report.title, &report.label], ["T", "L"]);
    let input = &action.input;
    let texts = [
        &input.title,
        &input.label,
        &input.confirm,
        &input.cancel,
        &input.text,
        &input.placeholder,
    ];
    assert_eq!(texts, ["IT", "IL", "IY", "IN", "IX", "IP"]);
    assert!(input.shows_placeholder);
    assert_eq!(input.history, InputHistory::File("~/inputs".to_owned()));
    let question = &action.question;
    let texts = [
        &question.title,
        &question.message,
        &question.confirm,
        &question.cancel,
    ];
    assert_eq!(texts, ["QT", "QM", "QY", "QN"]);
    assert_eq!(question.level, Level::Warning);
}

#[test]
fn a_command_that_cannot_be_split_is_named() {
    let actions = read("[gitg.actions.global \"a\"]\nname = First\ncommand = echo 'a\n");
    assert_eq!(actions.broken, ["First"]);
    assert!(actions.global.is_empty());
}
