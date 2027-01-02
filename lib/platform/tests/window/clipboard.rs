use super::{
    input::{KEY_A, KEY_C, KEY_CONTROL, KEY_V},
    observer::{Observer, eventually},
    probe::{Beginning, TestWindow, options},
};
use egui::Event;
use gitgrs_fixture::XServer;
use gitgrs_platform::{Patience, WindowOptions};
use pretty_assertions::assert_eq;
use std::{thread::sleep, time::Duration};
use x11rb::{
    CURRENT_TIME, NONE,
    errors::ReplyError,
    protocol::{
        Event as XEvent,
        xproto::{
            AtomEnum, ConnectionExt as _, EventMask, PropMode, Property, SELECTION_NOTIFY_EVENT,
            SelectionNotifyEvent, SelectionRequestEvent, Window,
        },
    },
    wrapper::ConnectionExt as _,
};

/// More than a request may hold, in characters of one to four bytes.
fn large_text() -> String {
    (0..60_000)
        .map(|number| format!("{number} là số 🦀 thứ {number}\n"))
        .collect()
}

fn is_paste(event: &Event) -> bool {
    matches!(event, Event::Paste(_))
}

impl Observer {
    fn own(&self, window: Window, selection: &str) {
        let selection = self.atom(selection);
        let cookie = self
            .connection
            .set_selection_owner(window, selection, CURRENT_TIME);
        cookie.unwrap().check().unwrap();
    }

    /// Wait until the clipboard has a text.
    fn wait_for_copy(&self) {
        let clipboard = self.atom("CLIPBOARD");
        eventually("text in the clipboard", || {
            let cookie = self.connection.get_selection_owner(clipboard).unwrap();
            (cookie.reply().unwrap().owner != NONE).then_some(())
        });
    }

    fn next_request(&self) -> SelectionRequestEvent {
        self.wait_for("request for the text", |event| match event {
            XEvent::SelectionRequest(request) => Some(*request),
            _ => None,
        })
    }

    /// Answer a request with a property, or refuse it with the property `NONE`.
    fn answer(&self, request: &SelectionRequestEvent, property: u32) {
        let notice = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property,
        };
        let mask = EventMask::NO_EVENT;
        let cookie = self
            .connection
            .send_event(false, request.requestor, mask, notice);
        cookie.unwrap().check().unwrap();
    }

    /// Ask for a selection in a form. Returns the type of the answer and its bytes.
    fn convert(&self, window: Window, selection: &str, target: &str) -> Option<(u32, Vec<u8>)> {
        let property = self.atom("TEST_ANSWER");
        self.connection
            .convert_selection(
                window,
                self.atom(selection),
                self.atom(target),
                property,
                CURRENT_TIME,
            )
            .unwrap();
        let answer = self.wait_for("answer", |event| match event {
            XEvent::SelectionNotify(answer) => Some(answer.property),
            _ => None,
        });
        (answer != NONE).then(|| self.take(window, property))
    }

    /// Wait for the request for the text itself, after the one for the forms that there are.
    fn next_request_for_text(&self) -> SelectionRequestEvent {
        loop {
            let request = self.next_request();
            if request.target == self.atom("UTF8_STRING") {
                return request;
            }
            self.answer(&request, NONE);
        }
    }

    /// Add bytes to the answer to a request.
    fn append(
        &self,
        request: &SelectionRequestEvent,
        kind: u32,
        bytes: &[u8],
    ) -> Result<(), ReplyError> {
        let SelectionRequestEvent {
            requestor,
            property,
            ..
        } = *request;
        self.connection
            .change_property8(PropMode::APPEND, requestor, property, kind, bytes)?
            .check()
    }

    /// Wait until the window does not wait for an answer any more.
    fn wait_for_end_of(&self, request: &SelectionRequestEvent) {
        eventually("end of the transfer", || {
            let cookie = self.connection.get_geometry(request.requestor).unwrap();
            cookie.reply().is_err().then_some(())
        });
    }

    fn take(&self, window: Window, property: u32) -> (u32, Vec<u8>) {
        let cookie =
            self.connection
                .get_property(true, window, property, AtomEnum::ANY, 0, u32::MAX);
        let reply = cookie.unwrap().reply().unwrap();
        (reply.type_, reply.value)
    }
}

#[test]
fn a_copied_text_is_pasted_in_another_window() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let beginning = Beginning {
        text: "một\nhai".to_owned(),
        ..Beginning::default()
    };
    let source = TestWindow::open_with(&observer, options(&server, "Source"), beginning);
    observer.press_with(KEY_CONTROL, KEY_A);
    observer.press_with(KEY_CONTROL, KEY_C);
    source.events_until("the copy", |event| *event == Event::Copy);
    observer.wait_for_copy();
    let target = TestWindow::open(&server, &observer, "Target");
    observer.press_with(KEY_CONTROL, KEY_V);
    target.wait_for("the text", |report| report.text == "một\nhai");
    source.close();
    target.close();
}

#[test]
fn a_window_pastes_its_own_text() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let beginning = Beginning {
        text: "ab".to_owned(),
        ..Beginning::default()
    };
    let window = TestWindow::open_with(&observer, options(&server, "Alone"), beginning);
    for key in [KEY_A, KEY_C, KEY_V, KEY_V] {
        observer.press_with(KEY_CONTROL, key);
    }
    window.wait_for("the text twice", |report| report.text == "abab");
    window.close();
}

#[test]
fn a_text_that_is_copied_elsewhere_replaces_the_own_one() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Source");
    window.order(|ui, _| ui.ctx().copy_text("old".to_owned()));
    observer.wait_for_copy();
    observer.own(observer.hidden_window(), "CLIPBOARD");
    observer.press_with(KEY_CONTROL, KEY_V);
    let request = observer.next_request();
    assert_eq!(request.selection, observer.atom("CLIPBOARD"));
    window.close();
}

/// ICCCM asks every owner of a selection to support the target `MULTIPLE`.
#[test]
fn a_program_may_ask_for_several_forms_at_once() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Source");
    window.order(|ui, _| ui.ctx().copy_text("text".to_owned()));
    observer.wait_for_copy();
    let reader = observer.hidden_window();
    let [text, png, first, second] =
        ["UTF8_STRING", "image/png", "TEST_FIRST", "TEST_SECOND"].map(|name| observer.atom(name));
    let pairs = [text, first, png, second];
    let property = observer.atom("TEST_ANSWER");
    let kind = observer.atom("ATOM_PAIR");
    observer
        .connection
        .change_property32(PropMode::REPLACE, reader, property, kind, &pairs)
        .unwrap();
    let (_, answers) = observer.convert(reader, "CLIPBOARD", "MULTIPLE").unwrap();
    let (answers, _) = answers.as_chunks();
    let answers: Vec<_> = answers.iter().copied().map(u32::from_ne_bytes).collect();
    assert_eq!(answers, [text, first, NONE, second]);
    assert_eq!(observer.take(reader, first), (text, b"text".to_vec()));
    window.close();
}

#[test]
fn a_large_text_goes_from_one_window_to_another() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let source = TestWindow::open(&server, &observer, "Source");
    source.order(|ui, _| ui.ctx().copy_text(large_text()));
    observer.wait_for_copy();
    let target = TestWindow::open(&server, &observer, "Target");
    target.without_field();
    observer.press_with(KEY_CONTROL, KEY_V);
    let events = target.events_until("the text", is_paste);
    let text = large_text();
    assert!(text.len() > 1_500_000);
    // A message with both texts would be too long to read.
    assert!(events.last() == Some(&Event::Paste(text)));
    source.close();
    target.close();
}

#[test]
fn other_programs_read_the_text_in_the_form_that_they_know() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Source");
    window.order(|ui, _| ui.ctx().copy_text("café ế".to_owned()));
    observer.wait_for_copy();
    let reader = observer.hidden_window();
    let convert = |target| observer.convert(reader, "CLIPBOARD", target);

    let (_, targets) = convert("TARGETS").unwrap();
    let (targets, _) = targets.as_chunks();
    let targets: Vec<_> = targets.iter().copied().map(u32::from_ne_bytes).collect();
    for target in [
        "UTF8_STRING",
        "text/plain;charset=utf-8",
        "STRING",
        "TARGETS",
        "TIMESTAMP",
    ] {
        assert!(targets.contains(&observer.atom(target)), "{target}");
    }
    let utf8 = "café ế".as_bytes().to_vec();
    assert_eq!(
        convert("UTF8_STRING"),
        Some((observer.atom("UTF8_STRING"), utf8)),
    );
    let latin1 = b"caf\xe9 ?".to_vec();
    assert_eq!(convert("STRING"), Some((AtomEnum::STRING.into(), latin1)));
    assert_eq!(convert("image/png"), None);
    let (kind, since) = convert("TIMESTAMP").unwrap();
    assert_eq!((kind, since.len()), (AtomEnum::INTEGER.into(), 4));
    window.close();
}

#[test]
fn a_program_from_before_icccm_gets_the_text() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Source");
    window.order(|ui, _| ui.ctx().copy_text("text".to_owned()));
    observer.wait_for_copy();
    let reader = observer.hidden_window();
    let target = observer.atom("UTF8_STRING");
    let selection = observer.atom("CLIPBOARD");
    let time = CURRENT_TIME;
    // It does not say where it expects the answer.
    let cookie = observer
        .connection
        .convert_selection(reader, selection, target, NONE, time);
    cookie.unwrap().check().unwrap();
    let property = observer.wait_for("answer", |event| match event {
        XEvent::SelectionNotify(answer) => Some(answer.property),
        _ => None,
    });
    assert_eq!(observer.take(reader, property), (target, b"text".to_vec()));
    window.close();
}

#[test]
fn a_reader_gets_a_large_text_in_parts() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Source");
    window.order(|ui, _| ui.ctx().copy_text(large_text()));
    observer.wait_for_copy();
    let reader = observer.hidden_window();
    observer.watch(reader, EventMask::PROPERTY_CHANGE);
    let (kind, _) = observer
        .convert(reader, "CLIPBOARD", "UTF8_STRING")
        .unwrap();
    assert_eq!(kind, observer.atom("INCR"));
    let property = observer.atom("TEST_ANSWER");
    let mut received = Vec::new();
    loop {
        observer.wait_for("next part", |event| match event {
            XEvent::PropertyNotify(change) => {
                (change.atom == property && change.state == Property::NEW_VALUE).then_some(())
            }
            _ => None,
        });
        let (_, part) = observer.take(reader, property);
        if part.is_empty() {
            break;
        }
        received.extend(part);
    }
    assert!(received == large_text().as_bytes());
    window.close();
}

/// Some programs offer nothing but Latin-1, and some do not say what they offer.
#[test]
fn a_text_comes_from_a_program_that_knows_less() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Target");
    let owner = observer.hidden_window();
    observer.own(owner, "CLIPBOARD");
    observer.press_with(KEY_CONTROL, KEY_V);
    loop {
        let request = observer.next_request();
        if request.target != u32::from(AtomEnum::STRING) {
            observer.answer(&request, NONE);
            continue;
        }
        let (property, bytes) = (request.property, b"na\xefve");
        observer
            .connection
            .change_property8(
                PropMode::REPLACE,
                request.requestor,
                property,
                AtomEnum::STRING,
                bytes,
            )
            .unwrap();
        observer.answer(&request, property);
        break;
    }
    window.wait_for("the text", |report| report.text == "naïve");
    window.close();
}

/// The text would go to whatever has the focus by then.
#[test]
fn a_text_that_comes_too_late_is_not_pasted() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let options = WindowOptions {
        patience: Patience {
            clipboard: Duration::from_millis(200),
            ..Patience::default()
        },
        ..options(&server, "Target")
    };
    let window = TestWindow::open_with(&observer, options, Beginning::default());
    window.without_field();
    observer.own(observer.hidden_window(), "CLIPBOARD");
    observer.press_with(KEY_CONTROL, KEY_V);
    let request = observer.next_request();
    observer.wait_for_end_of(&request);
    assert_nothing_pasted(&observer, &window);
    window.close();
}

const MEGABYTE: usize = 1024 * 1024;

/// Press a key, and check that no text was pasted before.
fn assert_nothing_pasted(observer: &Observer, window: &TestWindow) {
    observer.press_key(KEY_A);
    let events = window.events_until("a key", |event| matches!(event, Event::Text(_)));
    assert!(!events.iter().any(is_paste));
}

#[test]
fn a_text_that_is_too_long_is_not_pasted() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Target");
    window.without_field();
    observer.own(observer.hidden_window(), "CLIPBOARD");
    observer.press_with(KEY_CONTROL, KEY_V);
    let request = observer.next_request_for_text();
    let megabyte = [b'x'; MEGABYTE];
    for _ in 0..65 {
        observer
            .append(&request, request.target, &megabyte)
            .unwrap();
    }
    observer.answer(&request, request.property);
    observer.wait_for_end_of(&request);
    assert_nothing_pasted(&observer, &window);
    window.close();
}

/// The owner sends the text in parts, and need not know how long it is.
#[test]
fn a_text_that_becomes_too_long_is_given_up() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Target");
    window.without_field();
    observer.own(observer.hidden_window(), "CLIPBOARD");
    observer.press_with(KEY_CONTROL, KEY_V);
    let request = observer.next_request_for_text();
    observer.watch(request.requestor, EventMask::PROPERTY_CHANGE);
    observer
        .append(&request, observer.atom("INCR"), &[])
        .unwrap();
    observer.answer(&request, request.property);
    observer.wait_for("request for the first part", |event| match event {
        XEvent::PropertyNotify(change) => (change.state == Property::DELETE).then_some(()),
        _ => None,
    });
    let megabyte = [b'x'; MEGABYTE];
    for _ in 0..65 {
        // It fails once the window has given up.
        let _ = observer.append(&request, request.target, &megabyte);
    }
    observer.wait_for_end_of(&request);
    assert_nothing_pasted(&observer, &window);
    window.close();
}

#[test]
fn a_program_that_does_not_answer_holds_nothing_up() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Target");
    observer.own(observer.hidden_window(), "CLIPBOARD");
    observer.press_with(KEY_CONTROL, KEY_V);
    observer.next_request();
    observer.press_key(KEY_A);
    window.wait_for("a later key", |report| report.text == "a");
    window.close();
}

/// Without a clipboard manager, the text is gone with its window.
#[test]
fn a_closing_window_gives_its_text_to_the_clipboard_manager() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let manager = observer.hidden_window();
    observer.own(manager, "CLIPBOARD_MANAGER");
    let window = TestWindow::open(&server, &observer, "Source");
    window.order(|ui, _| ui.ctx().copy_text("to keep".to_owned()));
    observer.wait_for_copy();
    window.order(|_, window| window.close());
    let request = observer.next_request();
    assert_eq!(request.target, observer.atom("SAVE_TARGETS"));
    // The manager takes its time, and the window waits for it.
    sleep(Duration::from_millis(50));
    let (_, kept) = observer
        .convert(manager, "CLIPBOARD", "UTF8_STRING")
        .unwrap();
    assert_eq!(kept, b"to keep");
    observer.answer(&request, request.property);
    window.closes_well();
}
