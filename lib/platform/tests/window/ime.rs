use super::{
    input::{KEY_A, KEY_RETURN, KEY_S},
    observer::Observer,
    probe::{Beginning, PATIENCE, TestWindow, options},
};
use egui::{Event, ImeEvent};
use gitgrs_fixture::XServer;
use gitgrs_platform::{Environment, WindowOptions};
use pretty_assertions::assert_eq;
use std::{
    sync::mpsc::{Receiver, Sender, TryRecvError, channel},
    thread::{self, JoinHandle, sleep},
    time::Duration,
};
use x11rb::{
    connection::Connection, protocol::xproto::KeyPressEvent, rust_connection::RustConnection,
};
use xim::{
    InputStyle, Point, Server as XimServer, ServerError, ServerHandler, UserInputContext,
    XimConnections, x11rb::X11rbServer,
};

const NAME: &str = "gitgrs_test";

/// What a window tells its input method.
#[derive(Debug, PartialEq)]
enum Heard {
    /// Where the text cursor is.
    Cursor(Point),
    Reset,
    FocusLost,
}

/// An input method that composes `â` from the key A and writes `ấ` for the key Return.
/// Every other key goes back to the window.
struct Composer {
    heard: Sender<Heard>,
}

type Composed<'context> = &'context mut UserInputContext<()>;

impl<Link: XimServer<XEvent = KeyPressEvent>> ServerHandler<Link> for Composer {
    type InputContextData = ();
    type InputStyleArray = [InputStyle; 1];

    fn new_ic_data(&mut self, _: &mut Link, _: InputStyle) -> Result<(), ServerError> {
        Ok(())
    }

    fn input_styles(&self) -> Self::InputStyleArray {
        [InputStyle::PREEDIT_CALLBACKS | InputStyle::STATUS_NOTHING]
    }

    fn filter_events(&self) -> u32 {
        1
    }

    fn handle_connect(&mut self, _: &mut Link) -> Result<(), ServerError> {
        Ok(())
    }

    fn handle_create_ic(
        &mut self,
        server: &mut Link,
        context: Composed<'_>,
    ) -> Result<(), ServerError> {
        server.set_event_mask(&context.ic, 1, 0)
    }

    fn handle_destroy_ic(
        &mut self,
        _: &mut Link,
        _: UserInputContext<()>,
    ) -> Result<(), ServerError> {
        Ok(())
    }

    fn handle_reset_ic(&mut self, _: &mut Link, _: Composed<'_>) -> Result<String, ServerError> {
        self.hear(Heard::Reset);
        Ok(String::new())
    }

    fn handle_set_focus(&mut self, _: &mut Link, _: Composed<'_>) -> Result<(), ServerError> {
        Ok(())
    }

    fn handle_unset_focus(&mut self, _: &mut Link, _: Composed<'_>) -> Result<(), ServerError> {
        self.hear(Heard::FocusLost);
        Ok(())
    }

    fn handle_set_ic_values(
        &mut self,
        _: &mut Link,
        context: Composed<'_>,
    ) -> Result<(), ServerError> {
        self.hear(Heard::Cursor(context.ic.preedit_spot()));
        Ok(())
    }

    fn handle_forward_event(
        &mut self,
        server: &mut Link,
        context: Composed<'_>,
        event: &KeyPressEvent,
    ) -> Result<bool, ServerError> {
        match event.detail {
            KEY_A => server.preedit_draw(&mut context.ic, "â")?,
            KEY_RETURN => {
                server.preedit_draw(&mut context.ic, "")?;
                server.commit(&context.ic, "ấ")?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl Composer {
    fn hear(&self, message: Heard) {
        // The test may be over.
        let _ = self.heard.send(message);
    }

    /// Answer the windows until `stopped` has no sender.
    fn serve(
        mut self,
        connection: &RustConnection,
        screen: usize,
        started: &Sender<()>,
        stopped: &Receiver<()>,
    ) {
        let mut server = X11rbServer::init(connection, screen, NAME, xim::ALL_LOCALES).unwrap();
        started.send(()).unwrap();
        let mut connections = XimConnections::new();
        while stopped.try_recv() == Err(TryRecvError::Empty) {
            match connection.poll_for_event().unwrap() {
                Some(event) => {
                    server
                        .filter_event(&event, &mut connections, &mut self)
                        .unwrap();
                }
                None => sleep(Duration::from_millis(1)),
            }
        }
    }
}

/// A running input method. It ends when this is dropped.
struct InputMethod {
    heard: Receiver<Heard>,
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl InputMethod {
    fn start(server: &XServer) -> Self {
        let (connection, screen) = RustConnection::connect(Some(server.display())).unwrap();
        let (hear, heard) = channel();
        let (stop, stopped) = channel();
        let (send_start, started) = channel();
        let composer = Composer { heard: hear };
        let serve = move || composer.serve(&connection, screen, &send_start, &stopped);
        let thread = thread::Builder::new().spawn(serve).unwrap();
        started.recv_timeout(PATIENCE).unwrap();
        Self {
            heard,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    /// Wait for a message that is as expected.
    fn wait_for<Output>(&self, is_expected: impl Fn(Heard) -> Option<Output>) -> Output {
        loop {
            let message = self.heard.recv_timeout(PATIENCE).unwrap();
            if let Some(found) = is_expected(message) {
                return found;
            }
        }
    }

    fn wait_for_cursor(&self) -> Point {
        self.wait_for(|message| match message {
            Heard::Cursor(spot) => Some(spot),
            _ => None,
        })
    }
}

impl Drop for InputMethod {
    fn drop(&mut self) {
        self.stop.take();
        let outcome = self.thread.take().unwrap().join();
        if !thread::panicking() {
            outcome.unwrap();
        }
    }
}

fn open(server: &XServer, observer: &Observer) -> TestWindow {
    let options = options(server, "Composing");
    let options = WindowOptions {
        environment: Environment {
            input_method: Some(NAME.to_owned()),
            ..options.environment
        },
        ..options
    };
    TestWindow::open_with(observer, options, Beginning::default())
}

fn is_preedit(event: &Event) -> bool {
    matches!(event, Event::Ime(ImeEvent::Preedit { text, .. }) if text == "â")
}

/// Compose a letter, and find it in the text.
fn compose(observer: &Observer, window: &TestWindow) {
    observer.press_key(KEY_A);
    window.events_until("what is being composed", is_preedit);
    observer.press_key(KEY_RETURN);
    window.wait_for("the letter", |report| report.text.ends_with('ấ'));
}

#[test]
fn an_input_method_composes_text() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let method = InputMethod::start(&server);
    let window = open(&server, &observer);
    let first = method.wait_for_cursor();
    compose(&observer, &window);
    observer.press_key(KEY_S);
    window.wait_for("a key that comes back", |report| report.text == "ấs");
    let moved = method.wait_for(|message| match message {
        Heard::Cursor(spot) if spot.x > first.x => Some(spot),
        _ => None,
    });
    assert_eq!(moved.y, first.y, "the text is on one line");

    window.without_field();
    method.wait_for(|message| (message == Heard::FocusLost).then_some(()));
    window.close();
}

#[test]
fn a_click_ends_what_is_being_composed() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let method = InputMethod::start(&server);
    let window = open(&server, &observer);
    method.wait_for_cursor();
    observer.press_key(KEY_A);
    window.events_until("what is being composed", is_preedit);
    observer.move_pointer((60, 60));
    observer.click(1);
    method.wait_for(|message| (message == Heard::Reset).then_some(()));
    // egui keeps the text, as if it had been typed.
    observer.press_key(KEY_S);
    window.wait_for("a later key", |report| report.text == "âs");
    window.close();
}

#[test]
fn an_input_method_may_start_after_the_window() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = open(&server, &observer);
    observer.press_key(KEY_A);
    window.wait_for("a plain key", |report| report.text == "a");
    let method = InputMethod::start(&server);
    method.wait_for_cursor();
    compose(&observer, &window);
    window.close();
}

/// The keys of an input method that is gone must not go with it.
#[test]
fn an_input_method_may_end_before_the_window() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let method = InputMethod::start(&server);
    let window = open(&server, &observer);
    method.wait_for_cursor();
    observer.press_key(KEY_A);
    window.events_until("what is being composed", is_preedit);
    drop(method);
    window.wait_for("an empty text", |report| report.text.is_empty());
    observer.press_key(KEY_S);
    window.wait_for("a plain key", |report| report.text == "s");
    window.close();
}
