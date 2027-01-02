use super::{
    compositor::{
        Behaviour, Compositor, State,
        seat::{KEY_A, KEY_C, KEY_V},
        selection::Kind,
    },
    open, open_with, start,
};
use crate::probe::{Beginning, TestWindow};
use egui::{Event, pos2};
use gitgrs_platform::{Patience, WindowOptions};
use pretty_assertions::assert_eq;
use std::{
    io::{PipeReader, PipeWriter, Read, Write, pipe},
    os::fd::OwnedFd,
    time::{Duration, Instant},
};
use wayland_server::protocol::{
    wl_data_device_manager::WlDataDeviceManager, wl_pointer::ButtonState, wl_seat::WlSeat,
};

const MIDDLE_BUTTON: u32 = 0x112;
const MEGABYTE: usize = 1024 * 1024;

fn open_with_text(compositor: &Compositor, text: &str) -> TestWindow {
    let beginning = Beginning {
        text: text.to_owned(),
        ..Beginning::default()
    };
    open_with(compositor, compositor.options("Text"), beginning)
}

/// Copy the whole text of the window. Returns the serial of the key press.
fn copy_all(compositor: &Compositor) -> u32 {
    let serial = compositor.act(|state| {
        state.press_shortcut(KEY_A);
        state.press_shortcut(KEY_C)
    });
    compositor.wait_for("copy", |state| {
        (state.selected(Kind::Clipboard).serial == Some(serial)).then_some(serial)
    })
}

/// Ask a window for its text in a form.
fn ask(compositor: &Compositor, kind: Kind, name: &str) -> PipeReader {
    let (reader, writer) = pipe().unwrap();
    let writer = OwnedFd::from(writer);
    compositor.act(|state| state.ask_window(kind, name, &writer));
    reader
}

fn read(mut reader: PipeReader) -> Vec<u8> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).unwrap();
    bytes
}

/// Wait until a window asks the test for a text. Returns the form and where it goes.
fn wait_for_question(compositor: &Compositor, kind: Kind) -> (String, PipeWriter) {
    let (name, pipe) = compositor.wait_for("question", |state| state.selected(kind).asked.pop());
    (name, pipe.into())
}

fn is_paste(event: &Event) -> bool {
    matches!(event, Event::Paste(_) | Event::MiddleClickPaste { .. })
}

/// Press the keys that paste, and see that nothing comes of it.
fn paste_nothing(compositor: &Compositor, window: &TestWindow) {
    compositor.act(|state| {
        state.press_shortcut(KEY_V);
        state.press_shortcut(KEY_A);
    });
    let events = window.events_until("the key after", |event| {
        matches!(
            event,
            Event::Key {
                key: egui::Key::A,
                ..
            },
        )
    });
    assert!(!events.iter().any(is_paste), "{events:?}");
}

#[test]
fn other_programs_read_a_copied_text_in_the_form_that_they_know() {
    let compositor = start();
    let window = open_with_text(&compositor, "naïve 日本");
    copy_all(&compositor);
    let forms = [
        "UTF8_STRING",
        "text/plain;charset=utf-8",
        "text/plain",
        "STRING",
    ];
    let offered = compositor.act(|state| state.offered(Kind::Clipboard));
    assert_eq!(offered.unwrap(), forms);
    for form in forms {
        let expected = match form {
            "STRING" => b"na\xefve ??".to_vec(),
            _ => "naïve 日本".into(),
        };
        assert_eq!(read(ask(&compositor, Kind::Clipboard, form)), expected);
    }
    assert_eq!(read(ask(&compositor, Kind::Clipboard, "text/html")), b"");
    window.close();
}

#[test]
fn a_window_pastes_its_own_text_without_asking_anyone() {
    for missing in [&[][..], &["wl_data_device_manager"]] {
        let compositor = Compositor::start(Behaviour {
            missing: missing.to_vec(),
            ..Behaviour::default()
        });
        let window = open_with_text(&compositor, "ab");
        compositor.act(|state| {
            for key in [KEY_A, KEY_C, KEY_V, KEY_V] {
                state.press_shortcut(key);
            }
        });
        window.wait_for("the text twice", |report| report.text == "abab");
        window.close();
    }
}

#[test]
fn a_text_comes_from_another_program_in_its_best_form() {
    for (offered, expected, bytes) in [
        (
            &["text/html", "STRING", "text/plain;charset=UTF-8"][..],
            "text/plain;charset=UTF-8",
            "naïve\r\n".as_bytes(),
        ),
        (&["STRING"], "STRING", b"na\xefve\n"),
    ] {
        let compositor = start();
        let window = open(&compositor);
        compositor.act(|state| {
            state.offer_types(Kind::Clipboard, offered);
            state.press_shortcut(KEY_V);
        });
        let (form, mut pipe) = wait_for_question(&compositor, Kind::Clipboard);
        assert_eq!(form, expected);
        let (start, end) = bytes.split_at_checked(3).unwrap();
        pipe.write_all(start).unwrap();
        window.settle();
        pipe.write_all(end).unwrap();
        drop(pipe);
        window.wait_for("the text", |report| report.text == "naïve\n");
        window.close();
    }
}

#[test]
fn what_is_no_text_is_not_asked_for() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.offer_types(Kind::Clipboard, &["image/png"]);
    });
    paste_nothing(&compositor, &window);
    let asked = compositor.act(|state| state.selected(Kind::Clipboard).asked.len());
    assert_eq!(asked, 0);
    window.close();
}

#[test]
fn a_text_that_is_copied_elsewhere_replaces_the_own_one() {
    let compositor = start();
    let window = open_with_text(&compositor, "own");
    copy_all(&compositor);
    compositor.act(|state| state.offer_types(Kind::Clipboard, &["UTF8_STRING"]));
    window.settle();
    compositor.act(|state| state.press_shortcut(KEY_V));
    let (_, mut pipe) = wait_for_question(&compositor, Kind::Clipboard);
    pipe.write_all(b"other").unwrap();
    drop(pipe);
    window.wait_for("the other text", |report| report.text == "other");
    window.close();
}

/// The compositor takes a text only with something that the user did.
#[test]
fn a_text_that_only_the_window_has_gives_way_to_one_that_is_copied_elsewhere() {
    let compositor = start();
    let window = open(&compositor);
    window.order(|ui, _| ui.ctx().copy_text("own".to_owned()));
    window.settle();
    compositor.act(|state| state.press_shortcut(KEY_V));
    window.wait_for("the own text", |report| report.text == "own");
    compositor.act(|state| {
        state.offer_types(Kind::Clipboard, &["UTF8_STRING"]);
        state.press_shortcut(KEY_A);
        state.press_shortcut(KEY_V);
    });
    let (_, mut pipe) = wait_for_question(&compositor, Kind::Clipboard);
    pipe.write_all(b"other").unwrap();
    drop(pipe);
    window.wait_for("the other text", |report| report.text == "other");
    window.close();
}

#[test]
fn a_text_cannot_be_pasted_once_its_program_is_gone() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.offer_types(Kind::Clipboard, &["UTF8_STRING"]);
        state.offer_nothing(Kind::Clipboard);
    });
    paste_nothing(&compositor, &window);
    let asked = compositor.act(|state| state.selected(Kind::Clipboard).asked.len());
    assert_eq!(asked, 0);
    window.close();
}

/// A compositor says that there is nothing to paste each time the window gets the focus.
#[test]
fn a_text_that_only_the_window_has_outlasts_an_empty_clipboard() {
    let compositor = start();
    let window = open(&compositor);
    window.order(|ui, _| ui.ctx().copy_text("own".to_owned()));
    window.settle();
    compositor.act(|state| {
        state.offer_nothing(Kind::Clipboard);
        state.press_shortcut(KEY_V);
    });
    window.wait_for("the own text", |report| report.text == "own");
    window.close();
}

/// Each side of a pipe holds no more than a small part of such a text.
#[test]
fn a_large_text_goes_both_ways_while_the_window_goes_on() {
    let compositor = start();
    let text = "0123456789abcde\n".repeat(3 * MEGABYTE / 16);
    let window = open(&compositor);
    window.without_field();
    let copied = text.clone();
    compositor.act(|state| state.press_shortcut(KEY_A));
    window.order(move |ui, _| ui.ctx().copy_text(copied));
    compositor.wait_for("copy", |state| state.offered(Kind::Clipboard));
    let reader = ask(&compositor, Kind::Clipboard, "UTF8_STRING");
    window.settle();
    window.order(|_, _| {});
    assert!(window.has_frame_within(Duration::from_secs(5)), "it waits");
    assert!(read(reader) == text.as_bytes());

    compositor.act(|state| state.offer_types(Kind::Clipboard, &["UTF8_STRING"]));
    window.settle();
    compositor.act(|state| state.press_shortcut(KEY_V));
    let (_, mut pipe) = wait_for_question(&compositor, Kind::Clipboard);
    pipe.write_all(text.as_bytes()).unwrap();
    drop(pipe);
    let events = window.events_until("the text", is_paste);
    assert!(events.last() == Some(&Event::Paste(text)));
    window.close();
}

/// The text would go to whatever has the focus by then.
#[test]
fn a_program_that_does_not_go_on_is_given_up() {
    let compositor = start();
    let options = WindowOptions {
        patience: Patience {
            clipboard: Duration::from_millis(200),
            ..Patience::default()
        },
        ..compositor.options("Patience")
    };
    let window = open_with(&compositor, options, Beginning::default());
    // The cursor of the field blinks, which would wake the window now and then.
    window.without_field();
    compositor.act(|state| {
        state.offer_types(Kind::Clipboard, &["UTF8_STRING"]);
        state.press_shortcut(KEY_V);
    });
    let (_, mut pipe) = wait_for_question(&compositor, Kind::Clipboard);
    pipe.write_all(b"too ").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(pipe.write_all(b"late").is_err(), "the window still listens");
    drop(pipe);
    compositor.act(|state| state.press_shortcut(KEY_A));
    let events = window.events_until("the key after", |event| {
        matches!(
            event,
            Event::Key {
                key: egui::Key::A,
                ..
            },
        )
    });
    assert!(!events.iter().any(is_paste), "{events:?}");
    window.close();
}

/// A program that asks again and again would otherwise use up the memory.
#[test]
fn only_so_many_programs_get_a_text_at_once() {
    let compositor = start();
    let window = open_with_text(&compositor, &"x".repeat(MEGABYTE));
    copy_all(&compositor);
    let mut readers: Vec<_> = (0..33)
        .map(|_| ask(&compositor, Kind::Clipboard, "STRING"))
        .collect();
    let last = readers.pop().unwrap();
    assert_eq!(read(last), []);
    for reader in readers {
        assert_eq!(read(reader).len(), MEGABYTE);
    }
    window.close();
}

#[test]
fn a_selected_text_is_pasted_with_the_middle_button() {
    let compositor = start();
    let window = open_with_text(&compositor, "selected");
    compositor.act(|state| state.press_shortcut(KEY_A));
    window.order(|_, window| window.set_primary_selection("one\ntwo"));
    compositor.wait_for("selection", |state| state.offered(Kind::Primary));
    let text = read(ask(&compositor, Kind::Primary, "text/plain"));
    assert_eq!(text, b"one\ntwo");
    let is_copied = compositor.act(|state| state.offered(Kind::Clipboard).is_some());
    assert!(!is_copied, "a selection is no copy");

    compositor.act(|state| {
        state.offer_types(Kind::Primary, &["UTF8_STRING"]);
        state.point(30.0, 40.0);
        state.button(MIDDLE_BUTTON, ButtonState::Pressed);
        state.button(MIDDLE_BUTTON, ButtonState::Released);
    });
    let (_, mut pipe) = wait_for_question(&compositor, Kind::Primary);
    pipe.write_all(b"three").unwrap();
    drop(pipe);
    let events = window.events_until("the text", is_paste);
    let pasted = Event::MiddleClickPaste {
        pos: pos2(30.0, 40.0),
        text: "three".to_owned(),
    };
    assert_eq!(events.last(), Some(&pasted));
    window.close();
}

/// A program that keeps what is copied may begin to read it only then.
#[test]
fn a_closing_window_still_gives_its_text_away() {
    let compositor = start();
    let text = "x".repeat(MEGABYTE);
    let window = open_with_text(&compositor, &text);
    copy_all(&compositor);
    let reader = ask(&compositor, Kind::Clipboard, "UTF8_STRING");
    window.order(|_, window| window.close());
    compositor.wait_for("end of the window", |state: &mut State| {
        state.surfaces.is_empty().then_some(())
    });
    assert!(read(reader) == text.as_bytes());
    window.closes_well();
}

/// Nobody reads the text, and the user does not wait for that.
#[test]
fn a_reader_that_does_nothing_does_not_keep_a_window_open() {
    let compositor = start();
    let window = open_with_text(&compositor, &"x".repeat(MEGABYTE));
    copy_all(&compositor);
    let _reader = ask(&compositor, Kind::Clipboard, "UTF8_STRING");
    window.close();
}

/// The compositor would keep each of them as long as the window is open.
#[test]
fn a_text_that_is_replaced_is_offered_no_more() {
    let compositor = start();
    let window = open_with_text(&compositor, "text");
    for _ in 0..3 {
        copy_all(&compositor);
    }
    compositor.wait_for("end of the earlier texts", |state| {
        (state.selected(Kind::Clipboard).source_count() == 1).then_some(())
    });
    compositor.act(|state| state.offer_types(Kind::Clipboard, &["UTF8_STRING"]));
    compositor.wait_for("end of the last text", |state| {
        (state.selected(Kind::Clipboard).source_count() == 0).then_some(())
    });
    window.close();
}

/// The compositor would keep each of them as long as the window is open.
#[test]
fn what_is_offered_no_more_is_given_back() {
    let compositor = start();
    let window = open(&compositor);
    for kind in [Kind::Clipboard, Kind::Primary] {
        for _ in 0..3 {
            compositor.act(|state| state.offer_types(kind, &["UTF8_STRING"]));
        }
        compositor.wait_for("end of the earlier offers", |state| {
            (state.selected(kind).offer_count() == 1).then_some(())
        });
    }
    // Nothing can be dropped on a window.
    compositor.act(|state| state.drag_over(&["UTF8_STRING"]));
    compositor.wait_for("end of the drag", |state| {
        (state.selected(Kind::Clipboard).offer_count() == 1).then_some(())
    });
    window.close();
}

/// The first versions of the protocol know no way to give a device back.
#[test]
fn a_user_who_is_gone_takes_the_clipboards_along() {
    for version in [1, 3] {
        let compositor = Compositor::start(Behaviour {
            missing: vec!["wl_data_device_manager", "wl_seat"],
            ..Behaviour::default()
        });
        let seat = compositor.act(|state| {
            let handle = state.handle.clone();
            handle.create_global::<State, WlDataDeviceManager, _>(version, ());
            handle.create_global::<State, WlSeat, _>(9, ())
        });
        let window = open_with_text(&compositor, "text");
        copy_all(&compositor);
        let count = |state: &mut State| {
            [Kind::Clipboard, Kind::Primary].map(|kind| state.selected(kind).device_count())
        };
        assert_eq!(compositor.act(count), [1, 1]);
        compositor.act(|state| state.handle.remove_global::<State>(seat));
        let left = if version == 1 { [1, 0] } else { [0, 0] };
        compositor.wait_for("end of the devices", |state| {
            (count(state) == left).then_some(())
        });
        window.settle();
        window.close();
    }
}

/// A window has to wait only for a program that is still reading.
#[test]
fn a_window_closes_at_once_if_nobody_reads_its_text() {
    let times = (0..3).map(|_| {
        let compositor = start();
        let window = open_with_text(&compositor, "text");
        copy_all(&compositor);
        let start = Instant::now();
        window.close();
        start.elapsed()
    });
    // One of them may have met with a busy computer.
    assert!(times.min() < Some(Duration::from_millis(900)));
}
