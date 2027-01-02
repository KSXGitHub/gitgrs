use crate::{env::WindowCommand, testing::Stage};
use egui::{Event, ImeEvent, Key, Modifiers, lerp, pos2, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_settings::ThemeChoice;
use pretty_assertions::assert_eq;

const COPY: &str = "Copy the email address";
const WRITE: &str = "Open the email client";
const CLOSE: &str = "Close";
const ADDRESS: &str = "ada+git@a.dev";

/// A commit of somebody with an address, and with a message.
fn stage(address: &str, message: &str) -> (Fixture, Stage) {
    let fixture = Fixture::new();
    fixture.write("one", "1\n");
    fixture.git(["add", "one"]);
    let author = format!("--author=Ada <{address}>");
    fixture.git(["commit", "--quiet", "-m", message, &author]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Committed by");
    (fixture, stage)
}

/// Click on the address of the author.
fn opened() -> (Fixture, Stage) {
    let (fixture, mut stage) = stage(ADDRESS, "Begin");
    stage.click(ADDRESS);
    stage.wait_for(COPY);
    stage.frame();
    (fixture, stage)
}

/// What Ctrl+C puts in the clipboard.
fn copied(stage: &mut Stage) -> Option<String> {
    stage.copied = None;
    stage.send(Event::Copy);
    stage.copied.take()
}

fn links(stage: &Stage) -> Vec<&str> {
    let links = stage.commands.iter().filter_map(|command| match command {
        WindowCommand::OpenUri(link) => Some(link.as_str()),
        _ => None,
    });
    links.collect()
}

#[test]
fn an_address_is_selected_in_a_dialog() {
    let (_fixture, mut stage) = opened();
    stage.settled_picture("mail");
    assert_eq!(links(&stage), [""; 0]);
    assert!(stage.shows("Email address") && stage.shows(WRITE));
    assert_eq!(copied(&mut stage).as_deref(), Some(ADDRESS));
    let preferences = &stage.files.preferences;
    preferences.update(|preferences| preferences.interface.theme = ThemeChoice::Light);
    stage.settled_picture("mail-light");
}

#[test]
fn nothing_changes_the_address() {
    let (_fixture, mut stage) = opened();
    for event in [
        Event::Text("x".to_owned()),
        Event::Paste("somebody@else.dev".to_owned()),
        Event::Cut,
        Event::Ime(ImeEvent::Commit("字".to_owned())),
    ] {
        stage.send(event.clone());
        stage.frame();
        assert_eq!(copied(&mut stage).as_deref(), Some(ADDRESS), "{event:?}");
    }
    for (modifiers, key) in [
        (Modifiers::NONE, Key::Backspace),
        (Modifiers::NONE, Key::Delete),
        (Modifiers::COMMAND, Key::Z),
        (Modifiers::CTRL, Key::K),
        (Modifiers::CTRL, Key::W),
    ] {
        stage.key(modifiers, key);
        assert_eq!(copied(&mut stage).as_deref(), Some(ADDRESS), "{key:?}");
    }
}

#[test]
fn a_part_of_the_address_can_be_selected() {
    let (_fixture, mut stage) = opened();
    stage.key(Modifiers::NONE, Key::Home);
    assert_eq!(copied(&mut stage), None);
    for _ in 0..3 {
        stage.key(Modifiers::SHIFT, Key::ArrowRight);
    }
    assert_eq!(copied(&mut stage).as_deref(), Some("ada"));
    stage.send(Event::Text("x".to_owned()));
    stage.frame();
    assert_eq!(copied(&mut stage).as_deref(), Some("ada"));
}

#[test]
fn a_button_copies_the_address_and_says_so() {
    let (_fixture, mut stage) = opened();
    let place = stage.find(WRITE);
    stage.click(COPY);
    assert_eq!(stage.copied.take().as_deref(), Some(ADDRESS));
    stage.wait_for("Copied");
    stage.settled_picture("mail-copied");
    assert_eq!(stage.find(WRITE), place);
    stage.key(Modifiers::NONE, Key::Escape);
    stage.wait_until("the dialog to close", |stage| !stage.shows(WRITE));
    assert_eq!(links(&stage), [""; 0]);
    stage.click(ADDRESS);
    stage.wait_for(COPY);
}

#[test]
fn enter_copies_the_address() {
    let (_fixture, mut stage) = opened();
    for _ in 0..2 {
        stage.copied = None;
        stage.key(Modifiers::NONE, Key::Enter);
        assert_eq!(stage.copied.take().as_deref(), Some(ADDRESS));
        assert!(stage.shows("Copied"));
    }
    assert_eq!(copied(&mut stage).as_deref(), Some(ADDRESS));
}

#[test]
fn another_button_opens_the_program_for_mail() {
    let (_fixture, mut stage) = opened();
    stage.click(WRITE);
    stage.wait_until("the dialog to close", |stage| !stage.shows(WRITE));
    assert_eq!(links(&stage), ["mailto:ada%2Bgit@a.dev"]);
}

#[test]
fn tab_goes_from_the_address_to_every_button_and_back() {
    let (_fixture, mut stage) = opened();
    stage.key(Modifiers::NONE, Key::Tab);
    stage.key(Modifiers::NONE, Key::Space);
    assert_eq!(stage.copied.take().as_deref(), Some(ADDRESS));
    for _ in 0..3 {
        stage.key(Modifiers::NONE, Key::Tab);
    }
    assert_eq!(copied(&mut stage).as_deref(), Some(ADDRESS));
    for _ in 0..2 {
        stage.key(Modifiers::NONE, Key::Tab);
    }
    stage.key(Modifiers::NONE, Key::Space);
    assert_eq!(links(&stage), ["mailto:ada%2Bgit@a.dev"]);
}

#[test]
fn a_button_closes_the_dialog_and_does_nothing_else() {
    let (_fixture, mut stage) = opened();
    stage.click(CLOSE);
    stage.wait_until("the dialog to close", |stage| !stage.shows(WRITE));
    assert_eq!(stage.copied, None);
    assert_eq!(links(&stage), [""; 0]);
}

#[test]
fn a_click_beside_the_dialog_closes_it() {
    let (_fixture, mut stage) = opened();
    stage.click_at(pos2(20.0, 900.0));
    stage.wait_until("the dialog to close", |stage| !stage.shows(WRITE));
    assert_eq!(links(&stage), [""; 0]);
}

/// The subject and the other recipient of the link are left out.
#[test]
fn an_address_in_a_message_opens_the_same_dialog() {
    for (line, share) in [
        ("Ask ben@b.dev", 0.8),
        ("mailto:ben@b.dev?subject=Hi&cc=eve@c.dev", 0.3),
    ] {
        let (_fixture, mut stage) = stage(ADDRESS, &format!("Begin\n\n{line}"));
        stage.wait_for(line);
        let text = stage.find(line);
        stage.click_at(pos2(lerp(text.x_range(), share), text.center().y));
        stage.wait_for(COPY);
        stage.frame();
        assert_eq!(copied(&mut stage).as_deref(), Some("ben@b.dev"), "{line}");
        stage.click(WRITE);
        assert_eq!(links(&stage), ["mailto:ben@b.dev"], "{line}");
    }
    let (_fixture, mut stage) = stage(ADDRESS, "Ask ben@b.dev");
    stage.click("ben@b.dev");
    stage.wait_for(COPY);
}

#[test]
fn a_link_to_the_web_opens_at_once() {
    let (_fixture, mut stage) = stage(ADDRESS, "See https://a.example/x");
    stage.click("https://a.example/x");
    assert_eq!(links(&stage), ["https://a.example/x"]);
    assert!(!stage.shows(COPY));
}

#[test]
fn a_long_address_fits_in_a_narrow_window() {
    let (name, domain) = ("ada.".repeat(15), "long-label.".repeat(18));
    let address = format!("{name}ada@{domain}a.dev");
    let (_fixture, mut stage) = stage(&address, "Begin");
    let place = stage.find("ada.ada").left_center() + vec2(5.0, 0.0);
    stage.click_at(place);
    stage.wait_for(COPY);
    stage.settled_picture("mail-long");
    for width in [1366.0, 640.0, 430.0] {
        stage.screen.size = vec2(width, 480.0);
        stage.frame();
        stage.frame();
        stage.picture(&format!("mail-{width}"));
        for button in [COPY, WRITE, CLOSE] {
            let button = stage.find(button);
            assert!(button.left() > 0.0 && button.right() < width, "{width}");
            assert!(button.bottom() < 480.0, "{width}");
        }
        assert_eq!(copied(&mut stage).as_ref(), Some(&address));
    }
}
