use super::{
    Clipboard, MOST_TRANSFERS, Offer, PART_BYTES, hidden_window, outgoing::Outgoing,
    target::TextTarget,
};
use crate::{
    clipboard::{Paste, Selection},
    options::Environment,
    x11::display::Display,
};
use gitgrs_fixture::XServer;
use pretty_assertions::assert_eq;
use std::{
    cell::OnceCell,
    sync::Arc,
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        xproto::{
            Atom, ConnectionExt as _, SELECTION_REQUEST_EVENT, SelectionRequestEvent, Window,
        },
    },
};

const PATIENCE: Duration = Duration::from_secs(5);

fn connect(server: &XServer) -> Display {
    let environment = Environment {
        display: Some(server.display().to_owned()),
        ..Environment::default()
    };
    Display::connect(&environment).unwrap()
}

/// A clipboard with a text that takes several parts to send.
fn clipboard_with_long_text(display: &Display) -> Clipboard<'_> {
    let mut clipboard = Clipboard::new(display, PATIENCE).unwrap();
    let text = "x".repeat(2 * PART_BYTES);
    clipboard.offer(Selection::Clipboard, text).unwrap();
    clipboard
}

/// Ask for the text, and return whether the answer names the property.
fn request(clipboard: &mut Clipboard<'_>, requestor: Window, property: Atom) -> bool {
    let display = clipboard.display;
    let request = SelectionRequestEvent {
        response_type: SELECTION_REQUEST_EVENT,
        sequence: 0,
        time: CURRENT_TIME,
        owner: clipboard.window,
        requestor,
        selection: display.atoms.CLIPBOARD,
        target: display.atoms.UTF8_STRING,
        property,
    };
    let pasted = clipboard.handle(&Event::SelectionRequest(request)).unwrap();
    assert_eq!(pasted, None);
    display.connection.flush().unwrap();
    loop {
        // The requestor belongs to this connection, so the answer comes back to it.
        if let Event::SelectionNotify(answer) = display.connection.wait_for_event().unwrap() {
            assert!([property, NONE].contains(&answer.property));
            return answer.property == property;
        }
    }
}

#[test]
fn all_who_ask_for_a_text_share_its_bytes() {
    let offer = Offer {
        selection: Selection::Clipboard,
        text: "naïve".into(),
        latin1: OnceCell::new(),
        since: CURRENT_TIME,
    };
    for target in TextTarget::BEST_FIRST {
        let (one, other) = (offer.bytes(target), offer.bytes(target));
        assert!(Arc::ptr_eq(&one, &other), "{target:?}");
        assert_eq!(target.decode(&one), "naïve");
    }
}

#[test]
fn a_text_that_nobody_takes_is_given_up_at_its_deadline() {
    let Some(server) = XServer::start() else {
        return;
    };
    let display = connect(&server);
    let mut clipboard = clipboard_with_long_text(&display);
    assert_eq!(clipboard.deadline(), None);
    let before = Instant::now();
    let reader = hidden_window(&display).unwrap();
    assert!(request(&mut clipboard, reader, display.atoms.INCR));
    let deadline = clipboard.deadline().unwrap();
    assert!(deadline >= before + PATIENCE);
    clipboard
        .give_up_stalled(deadline - Duration::from_millis(1))
        .unwrap();
    assert_eq!(clipboard.deadline(), Some(deadline));
    clipboard.give_up_stalled(deadline).unwrap();
    assert_eq!(clipboard.deadline(), None);
}

#[test]
fn a_program_that_asks_again_gets_one_answer() {
    let Some(server) = XServer::start() else {
        return;
    };
    let display = connect(&server);
    let mut clipboard = clipboard_with_long_text(&display);
    let [one, other] = [(); 2].map(|()| hidden_window(&display).unwrap());
    let (first, second) = (display.atoms.INCR, display.atoms.TARGETS);
    for (requestor, property) in [(one, first), (one, first), (one, second), (other, first)] {
        assert!(request(&mut clipboard, requestor, property));
    }
    assert_eq!(clipboard.outgoing.len(), 3);
}

#[test]
fn a_reader_that_is_gone_is_sent_nothing_more() {
    let Some(server) = XServer::start() else {
        return;
    };
    let display = connect(&server);
    let mut clipboard = clipboard_with_long_text(&display);
    let [gone, other] = [(); 2].map(|()| hidden_window(&display).unwrap());
    for reader in [gone, other] {
        assert!(request(&mut clipboard, reader, display.atoms.INCR));
    }
    display.connection.destroy_window(gone).unwrap();
    display.connection.flush().unwrap();
    let end = loop {
        let event = display.connection.wait_for_event().unwrap();
        if matches!(event, Event::DestroyNotify(_)) {
            break event;
        }
    };
    assert_eq!(clipboard.handle(&end).unwrap(), None);
    let readers = clipboard.outgoing.iter();
    let readers: Vec<_> = readers.map(Outgoing::requestor).collect();
    assert_eq!(readers, [other]);
}

/// Each property that an answer may go to is another transfer.
#[test]
fn a_program_that_takes_nothing_is_refused_in_the_end() {
    let Some(server) = XServer::start() else {
        return;
    };
    let display = connect(&server);
    let mut clipboard = clipboard_with_long_text(&display);
    let reader = hidden_window(&display).unwrap();
    let answers = (1..).take(MOST_TRANSFERS + 5);
    let answers = answers.map(|property| request(&mut clipboard, reader, property));
    assert_eq!(
        answers.filter(|is_answered| *is_answered).count(),
        MOST_TRANSFERS,
    );
    // A text that goes at once needs no place among the transfers.
    clipboard
        .offer(Selection::Clipboard, "short".to_owned())
        .unwrap();
    assert!(request(&mut clipboard, reader, display.atoms.INCR));
}

#[test]
fn pastes_that_are_not_answered_are_given_up() {
    let Some(server) = XServer::start() else {
        return;
    };
    let display = connect(&server);
    let mut clipboard = Clipboard::new(&display, PATIENCE).unwrap();
    for _ in 0..MOST_TRANSFERS + 5 {
        assert_eq!(clipboard.ask(Paste::Clipboard).unwrap(), None);
    }
    assert_eq!(clipboard.incoming.len(), MOST_TRANSFERS);
    clipboard
        .give_up_stalled(Instant::now() + PATIENCE)
        .unwrap();
    assert_eq!(clipboard.deadline(), None);
}
