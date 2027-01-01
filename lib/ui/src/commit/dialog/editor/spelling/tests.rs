use crate::{
    commit::{dialog::tests::dialog_in, tests::opened},
    testing::Stage,
    theme::Theme,
};
use egui::{Event, Key, Modifiers, Rect, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

const WORDS: &str = "11\nadd/S\na\nthe\ncommit/S\nend\nfile/S\nin\nis\nmessage/S\nnew\nto\n";

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("old", "1\n", "Add a file");
    fixture.write("new", "1\n");
    fixture.git(["add", "new"]);
    fixture
}

/// The dialog of a user who has an English dictionary.
fn dialog(fixture: &Fixture) -> Stage {
    let stage = opened(fixture);
    stage.add_dictionary("en_US", WORDS);
    dialog_in(stage)
}

/// The waves under the text in the field, each with where it starts and ends.
fn waves(stage: &Stage) -> Vec<Rect> {
    stage.lines_in(Theme::dark().ink.error)
}

fn wait_for_waves(stage: &mut Stage, count: usize) {
    stage.wait_until(&format!("{count} waves"), |stage| {
        waves(stage).len() == count
    });
}

/// Let whatever is being looked up be found.
fn settle(stage: &mut Stage) {
    // One job loads the dictionary, and then another one looks the words up.
    stage.finish_jobs();
    stage.finish_jobs();
}

fn message(stage: &Stage) -> String {
    let shown = stage.texts().into_iter();
    let mut messages = shown.filter(|text| text.starts_with('Ä'));
    messages.next().unwrap_or_default().to_owned()
}

/// Click a word with the other button.
fn ask(stage: &mut Stage, wave: Rect) {
    stage.secondary_click_at(wave.center_top() - vec2(0.0, 4.0));
}

#[test]
fn unknown_words_are_underlined_where_they_are() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Add the comit\n\nThe mesage of `cde` is in lib/foo, teh end ");
    // The dictionary does not have "of".
    wait_for_waves(&mut stage, 4);
    stage.settled_picture("spelling");
    let text = stage.find("Add the comit");
    let first = *waves(&stage).first().expect("it is there");
    assert!(
        (first.top() - text.top()).abs() < 20.0,
        "{first:?} {text:?}",
    );
    assert!(first.left() > text.left() + 40.0, "{first:?} {text:?}");
    stage.screen.window.prefers_dark = Some(false);
    stage.settled_picture("spelling-light");
}

#[test]
fn a_word_is_not_underlined_while_it_is_typed() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("teh ");
    wait_for_waves(&mut stage, 1);
    stage.write("comi");
    settle(&mut stage);
    assert_eq!(waves(&stage).len(), 1);
    stage.key(Modifiers::NONE, Key::Home);
    wait_for_waves(&mut stage, 2);
}

#[test]
fn a_suggestion_takes_the_place_of_the_word() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Ä comit to add ");
    wait_for_waves(&mut stage, 2);
    let wave = *waves(&stage).last().expect("there are two");
    ask(&mut stage, wave);
    stage.wait_until("the suggestion", |stage| stage.texts().contains(&"commit"));
    stage.settled_picture("spelling-menu");
    stage.click("commit");
    stage.wait_for("Ä commit to add");
    wait_for_waves(&mut stage, 1);
    // The cursor is behind the word.
    stage.write("s");
    stage.wait_for("Ä commits to add");
    assert_eq!(message(&stage).trim(), "Ä commits to add");
}

#[test]
fn a_word_is_added_to_the_dictionary() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("rebase the commit ");
    wait_for_waves(&mut stage, 1);
    let wave = *waves(&stage).first().expect("there is one");
    ask(&mut stage, wave);
    stage.wait_for("No suggestions");
    stage.click("Add to dictionary");
    wait_for_waves(&mut stage, 0);
    assert!(stage.files.words.get().contains("rebase"));
    stage.write("rebase Rebase ");
    settle(&mut stage);
    assert_eq!(waves(&stage).len(), 0);
}

#[test]
fn the_language_is_chosen_in_the_menu() {
    let fixture = fixture();
    let stage = opened(&fixture);
    stage.add_dictionary("en_US", WORDS);
    stage.add_dictionary("vi_VN", "2\nsửa\nlỗi\n");
    let mut stage = dialog_in(stage);
    stage.write("Sửa the lỗi ");
    wait_for_waves(&mut stage, 2);
    let wave = *waves(&stage).first().expect("there are two");
    ask(&mut stage, wave);
    stage.wait_for("Language");
    stage.click("Language");
    stage.wait_for("vi_VN");
    stage.settled_picture("spelling-language");
    stage.click("vi_VN");
    wait_for_waves(&mut stage, 1);
    let preferences = stage.files.preferences.get();
    let language = preferences.commit.spelling_language.as_deref();
    assert_eq!(language, Some("vi_VN"));
}

#[test]
fn a_message_in_another_language_is_left_alone_unless_the_user_chose_the_dictionary() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Sửa lỗi the ");
    wait_for_waves(&mut stage, 2);
    stage.write("file ");
    settle(&mut stage);
    // Half of them are known.
    assert_eq!(waves(&stage).len(), 2);
    stage.write("khi cửa sổ thay đổi ");
    wait_for_waves(&mut stage, 0);
    settle(&mut stage);
    assert_eq!(waves(&stage).len(), 0);
    stage.act(|env| {
        env.files.preferences.update(|preferences| {
            preferences.commit.spelling_language = Some("en_US".to_owned());
        });
    });
    wait_for_waves(&mut stage, 7);
}

#[test]
fn checking_is_switched_off_and_on_in_the_menu() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("teh ");
    wait_for_waves(&mut stage, 1);
    let wave = *waves(&stage).first().expect("there is one");
    for expected in [0, 1] {
        ask(&mut stage, wave);
        stage.wait_for("Check spelling");
        stage.click("Check spelling");
        wait_for_waves(&mut stage, expected);
    }
}

#[test]
fn nothing_is_said_without_a_dictionary() {
    let fixture = fixture();
    let mut stage = dialog_in(opened(&fixture));
    stage.write("teh ");
    settle(&mut stage);
    assert_eq!(waves(&stage).len(), 0);
    let text = stage.find("teh");
    stage.secondary_click_at(text.left_center() + vec2(8.0, 0.0));
    stage.frame();
    assert!(!stage.shows("Check spelling"));
}

#[test]
fn a_broken_dictionary_is_named_in_the_menu() {
    let fixture = fixture();
    let stage = opened(&fixture);
    stage.add_dictionary("en_US", WORDS);
    let rules = "SET UTF-8\nSFX A Y many\n";
    stage.home.write("dictionaries/en_US.aff", rules);
    let mut stage = dialog_in(stage);
    stage.write("teh ");
    settle(&mut stage);
    let text = stage.find("teh");
    stage.secondary_click_at(text.left_center() + vec2(8.0, 0.0));
    stage.wait_for("The dictionary en_US is broken");
    stage.settled_picture("spelling-broken");
    assert_eq!(waves(&stage).len(), 0);
}

/// Only what can be seen is checked, so that the length of the message does not matter.
#[test]
fn a_message_of_a_megabyte_is_checked_where_it_is_seen() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    let message = "Add the file\n".repeat(80_000);
    stage.send(Event::Paste(format!("teh file\n{message}mesage ")));
    wait_for_waves(&mut stage, 1);
    // Typing goes to the end, where the cursor is.
    stage.write("teh ");
    wait_for_waves(&mut stage, 2);
}

#[test]
fn the_keyboard_opens_the_menu_at_the_cursor() {
    for (modifiers, key) in [(Modifiers::NONE, Key::Menu), (Modifiers::SHIFT, Key::F10)] {
        let fixture = fixture();
        let mut stage = dialog(&fixture);
        stage.write("Ä comit to add ");
        wait_for_waves(&mut stage, 2);
        for _ in 0..10 {
            stage.key(Modifiers::NONE, Key::ArrowLeft);
        }
        stage.key(modifiers, key);
        stage.wait_for("Add to dictionary");
        stage.wait_until("the suggestion", |stage| stage.texts().contains(&"commit"));
        stage.settled_picture("spelling-menu-by-key");
        let distance = stage.find("commit").min - stage.find("Ä comit").min;
        assert!((20.0..60.0).contains(&distance.x), "{distance:?}");
        assert!((10.0..50.0).contains(&distance.y), "{distance:?}");
        stage.key(Modifiers::NONE, Key::Escape);
        stage.wait_until("the menu to close", |stage| {
            !stage.shows("Add to dictionary")
        });
        assert!(stage.shows("Add signature"), "the dialog stays");
        // The field has the keyboard again.
        stage.write("x");
        stage.wait_until("the letter", |stage| message(stage).contains('x'));
        assert_eq!(message(&stage).trim(), "Ä comxit to add");
    }
}
