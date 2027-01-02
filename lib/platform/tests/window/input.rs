use super::{
    observer::{Observer, eventually},
    pointers::{cursor_file, run_with_themes},
    probe::{Beginning, PATIENCE, TestWindow, options},
};
use command_extra::CommandExtra;
use egui::{CursorIcon, Event, Key, Modifiers, MouseWheelUnit, PointerButton, pos2, vec2};
use gitgrs_fixture::XServer;
use pretty_assertions::assert_eq;
use std::{
    fs::{create_dir_all, write},
    io::{Write, stderr},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::tempdir;
use x11rb::protocol::{
    xkb::{self, ConnectionExt as _, Group},
    xproto::ModMask,
};

pub(super) const KEY_RETURN: u8 = 36;
pub(super) const KEY_CONTROL: u8 = 37;
pub(super) const KEY_A: u8 = 38;
pub(super) const KEY_S: u8 = 39;
const KEY_H: u8 = 43;
const KEY_I: u8 = 31;
const KEY_E: u8 = 26;
const KEY_QUOTE: u8 = 48;
const KEY_SHIFT: u8 = 50;
pub(super) const KEY_C: u8 = 54;
pub(super) const KEY_V: u8 = 55;

const WHEEL_UP: u8 = 4;
const WHEEL_DOWN: u8 = 5;
const WHEEL_RIGHT: u8 = 7;
const BUTTON_BACK: u8 = 8;
const BUTTON_FORWARD: u8 = 9;

fn is_released(event: &Event) -> bool {
    matches!(event, Event::Key { pressed: false, .. })
}

#[test]
fn keys_write_into_the_field_that_has_the_focus() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Typing");
    observer.press_with(KEY_SHIFT, KEY_H);
    observer.press_key(KEY_I);
    observer.press_key(KEY_RETURN);
    observer.press_key(KEY_I);
    window.wait_for("the text", |report| report.text == "Hi\ni");
    window.close();
}

#[test]
fn a_shortcut_writes_nothing() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Shortcut");
    observer.press_with(KEY_CONTROL, KEY_S);
    let events = window.events_until("the release", is_released);
    let press = Event::Key {
        key: Key::S,
        physical_key: Some(Key::S),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL | Modifiers::COMMAND,
    };
    assert!(events.contains(&press), "{events:?}");
    let has_text = events.iter().any(|event| matches!(event, Event::Text(_)));
    assert!(!has_text, "{events:?}");
    window.close();
}

/// A held key writes again and again, and goes up once.
#[test]
fn a_key_repeats_until_it_is_released() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Repeating");
    observer.hold_key(KEY_A);
    window.wait_for("a repetition", |report| report.text.len() >= 3);
    observer.release_key(KEY_A);
    observer.press_key(KEY_S);
    window.wait_for("a later key", |report| report.text.ends_with('s'));
    window.close();
}

/// Set the keyboard of the server. Returns whether the program for it runs.
fn has_set_layouts(server: &XServer, layouts: &[&str]) -> bool {
    let change = Command::new("setxkbmap")
        .with_args(["-display", server.display()])
        .with_args(layouts)
        .status();
    let has_set = change.is_ok_and(|status| status.success());
    if !has_set {
        writeln!(stderr().lock(), "skipped, because setxkbmap does not run").unwrap();
    }
    has_set
}

#[test]
fn dead_keys_compose_a_letter() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    if !has_set_layouts(&server, &["us", "intl"]) {
        return;
    }
    let window = TestWindow::open(&server, &observer, "Dead keys");
    let deadline = Instant::now() + PATIENCE;
    let mut text = String::new();
    // The window reads the sequences while it is open already.
    while !text.ends_with('é') {
        assert!(Instant::now() < deadline, "{text}");
        observer.press_key(KEY_QUOTE);
        observer.press_key(KEY_E);
        text = window
            .wait_for("another letter", |report| report.text.len() > text.len())
            .text;
    }
    window.close();
}

#[test]
fn a_shortcut_works_in_a_layout_without_latin_letters() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Layouts");
    // The layouts change while the window is open.
    if !has_set_layouts(&server, &["us,ru"]) {
        return;
    }
    let connection = &observer.connection;
    connection.xkb_use_extension(1, 0).unwrap().reply().unwrap();
    let keyboard = xkb::ID::USE_CORE_KBD.into();
    let none = ModMask::default();
    connection
        .xkb_latch_lock_state(keyboard, none, none, true, Group::M2, none, false, 0)
        .unwrap()
        .check()
        .unwrap();
    observer.press_key(KEY_S);
    window.wait_for("a Cyrillic letter", |report| report.text == "ы");
    observer.press_with(KEY_CONTROL, KEY_S);
    window.events_until(
        "the shortcut",
        |event| matches!(event, Event::Key { key: Key::S, modifiers, .. } if modifiers.command),
    );
    observer.press_key(KEY_I);
    window.wait_for("another letter", |report| report.text == "ыш");
    window.close();
}

#[test]
fn clicks_arrive_with_their_button_and_place() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Clicking");
    observer.move_pointer((120, 80));
    for (number, button) in [
        (1, PointerButton::Primary),
        (3, PointerButton::Secondary),
        (BUTTON_BACK, PointerButton::Extra1),
        (BUTTON_FORWARD, PointerButton::Extra2),
    ] {
        observer.click(number);
        let is_release =
            |event: &Event| matches!(event, Event::PointerButton { pressed: false, .. });
        let events = window.events_until("a release", is_release);
        for pressed in [true, false] {
            let click = Event::PointerButton {
                pos: pos2(120.0, 80.0),
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            assert!(events.contains(&click), "{button:?}: {events:?}");
        }
    }
    window.close();
}

/// egui zooms by itself, and the pointer has to follow.
#[test]
fn a_pointer_stays_in_place_when_the_user_zooms() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Zoomed");
    window.context.set_zoom_factor(2.0);
    window.settle();
    observer.move_pointer((80, 60));
    window.events_until("the pointer", |event| {
        *event == Event::PointerMoved(pos2(40.0, 30.0))
    });
    window.close();
}

/// Each step of the wheel scrolls once, whichever way the server reports it.
#[test]
fn the_wheel_scrolls_by_steps() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Scrolling");
    observer.move_pointer((120, 80));
    for button in [WHEEL_DOWN, WHEEL_DOWN, WHEEL_UP, WHEEL_RIGHT] {
        observer.click(button);
        // Two events of one time could hide that one of them is scrolled twice.
        sleep(Duration::from_millis(5));
    }
    observer.click(1);
    let events = window.events_until("the click", |event| {
        matches!(event, Event::PointerButton { pressed: false, .. })
    });
    let steps: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::MouseWheel { unit, delta, .. } => Some((*unit, *delta)),
            _ => None,
        })
        .collect();
    let down = vec2(0.0, -1.0);
    let expected =
        [down, down, vec2(0.0, 1.0), vec2(-1.0, 0.0)].map(|step| (MouseWheelUnit::Line, step));
    assert_eq!(steps, expected);
    window.close();
}

/// An installed theme may lack a shape, or there may be none.
#[test]
fn the_cursor_is_the_one_that_the_app_asks_for() {
    let themes = tempdir().unwrap();
    let cursors = themes.path().join("default/cursors");
    create_dir_all(&cursors).unwrap();
    for (name, byte) in [("default", 1), ("text", 2), ("pointer", 3)] {
        let file = cursor_file([(24, byte), (36, byte)]);
        write(cursors.join(name), file).unwrap();
    }
    run_with_themes("input::the_cursor_follows_the_app", themes.path());
}

#[test]
#[ignore = "needs the environment that another test gives it"]
fn the_cursor_follows_the_app() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Cursors");
    window.without_field();
    observer.move_pointer((60, 60));
    window.settle();
    let arrow = observer.cursor();
    let mut seen = vec![arrow];
    for icon in [CursorIcon::Text, CursorIcon::PointingHand] {
        window.order(move |ui, _| ui.ctx().set_cursor_icon(icon));
        let cursor = eventually("new cursor", || {
            Some(observer.cursor()).filter(|cursor| !seen.contains(cursor))
        });
        seen.push(cursor);
    }
    window.order(|ui, _| ui.ctx().set_cursor_icon(CursorIcon::None));
    eventually("cursor that cannot be seen", || {
        let pixels = observer.cursor();
        pixels.iter().all(|pixel| *pixel == 0).then_some(())
    });
    window.close();
}

#[test]
fn a_drag_goes_on_outside_the_window() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Dragging");
    observer.move_pointer((200, 150));
    observer.hold_button(1);
    observer.move_pointer((600, 500));
    observer.release_button(1);
    let events = window.events_until("the end", |event| *event == Event::PointerGone);
    let outside = pos2(600.0, 500.0);
    let released = Event::PointerButton {
        pos: outside,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    };
    let interesting: Vec<_> = events
        .into_iter()
        .filter(|event| *event != Event::PointerMoved(pos2(200.0, 150.0)))
        .skip_while(|event| !matches!(event, Event::PointerMoved(_)))
        .collect();
    assert_eq!(
        interesting,
        [Event::PointerMoved(outside), released, Event::PointerGone],
    );
    window.close();
}

#[test]
fn the_middle_button_pastes_the_selected_text() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let source = TestWindow::open(&server, &observer, "Source");
    source.order(|_, window| window.set_primary_selection("đã chọn"));
    source.settle();
    let options = options(&server, "Target");
    let target = TestWindow::open_with(&observer, options, Beginning::default());
    observer.move_pointer((60, 20));
    observer.click(2);
    target.wait_for("the pasted text", |report| report.text == "đã chọn");
    source.close();
    target.close();
}
