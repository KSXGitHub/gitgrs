use super::{Connection, LONGEST_LINE, LONGEST_MESSAGE, NAME_OWNER_CHANGED, Wait};
use crate::dbus::{Body, Call, Kind, Value, fake::FakeBus};
use command_extra::CommandExtra;
use pretty_assertions::assert_eq;
use std::{
    io::{self, BufRead, BufReader, ErrorKind, Write, pipe, stderr},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, channel},
    thread,
    time::{Duration, Instant},
};

/// A message bus that this test has to itself.
struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    /// `None` on a machine without the program.
    fn start() -> Option<Self> {
        let daemon = Command::new("dbus-daemon")
            .with_args(["--session", "--nofork", "--print-address"])
            .with_stdout(Stdio::piped())
            .with_stderr(Stdio::null())
            .spawn();
        match daemon {
            Ok(daemon) => Some(Self::new(daemon)),
            Err(error) => {
                writeln!(
                    stderr().lock(),
                    "skipped, because dbus-daemon does not run: {error}",
                )
                .unwrap();
                None
            }
        }
    }

    fn new(mut daemon: Child) -> Self {
        let mut address = String::new();
        let output = daemon.stdout.take().unwrap();
        BufReader::new(output).read_line(&mut address).unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
        }
    }

    fn connect(&self) -> Connection {
        Connection::open(&self.address, patience()).unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        self.daemon.kill().unwrap();
        self.daemon.wait().unwrap();
    }
}

fn patience() -> Wait<'static> {
    within(Duration::from_secs(10))
}

fn within(duration: Duration) -> Wait<'static> {
    Wait {
        deadline: Instant::now().checked_add(duration),
        stop: None,
    }
}

const NEW_NAMES: &str = "type='signal',member='NameOwnerChanged'";

const GET_ID: Call = Call {
    member: "GetId",
    ..super::BUS
};

#[test]
fn a_real_bus_answers() {
    let Some(bus) = Bus::start() else { return };
    let mut connection = bus.connect();
    assert!(
        connection.name().starts_with(":1."),
        "{}",
        connection.name(),
    );
    let has_owner = Call {
        member: "NameHasOwner",
        ..super::BUS
    };
    let body = Body::new().text("org.freedesktop.DBus");
    let reply = connection.call(has_owner, &body, &[], patience()).unwrap();
    assert_eq!(reply.kind, Kind::Return);
    assert_eq!(reply.values, [Value::Boolean(true)]);
}

#[test]
fn a_call_that_fails_is_answered_with_an_error() {
    let Some(bus) = Bus::start() else { return };
    let call = Call {
        destination: "org.example.Absent",
        ..GET_ID
    };
    let reply = bus
        .connect()
        .call(call, &Body::new(), &[], patience())
        .unwrap();
    assert_eq!(reply.kind, Kind::Error);
    assert_eq!(
        reply.error_name,
        "org.freedesktop.DBus.Error.ServiceUnknown",
    );
}

#[test]
fn a_signal_that_comes_before_an_answer_is_kept() {
    let Some(bus) = Bus::start() else { return };
    let mut connection = bus.connect();
    connection.subscribe(NEW_NAMES, patience()).unwrap();
    let newcomer = bus.connect();
    let reply = connection
        .call(GET_ID, &Body::new(), &[], patience())
        .unwrap();
    assert_eq!(reply.kind, Kind::Return);
    loop {
        // The bus tells each client about its own name first.
        let signal = connection.next_signal(patience()).unwrap();
        if signal.values.first().unwrap().as_text() == Some(newcomer.name()) {
            assert!(signal.is_signal(NAME_OWNER_CHANGED), "{signal:?}");
            return;
        }
    }
}

#[test]
fn nothing_waits_forever() {
    let Some(bus) = Bus::start() else { return };
    let mut connection = bus.connect();
    while connection
        .next_signal(within(Duration::from_millis(200)))
        .is_ok()
    {}
    let error = connection.next_signal(within(Duration::ZERO)).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TimedOut);

    let (stopped, stop) = pipe().unwrap();
    drop(stop);
    let wait = Wait {
        stop: Some(&stopped),
        ..patience()
    };
    let error = connection.next_signal(wait).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Interrupted);

    drop(bus);
    let error = connection.next_signal(patience()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnexpectedEof);
}

/// Call a method in the background. The text of the call is more than a socket holds.
fn call_with_long_text(bus: &FakeBus, patience_of_call: Duration) -> Receiver<io::Result<()>> {
    let address = bus.address();
    let (send_result, result) = channel();
    let call = move || {
        let mut connection = Connection::open(&address, patience()).unwrap();
        let body = Body::new().text(&long_text());
        let result = connection.call(GET_ID, &body, &[], within(patience_of_call));
        send_result.send(result.map(drop)).unwrap();
    };
    thread::Builder::new().spawn(call).unwrap();
    result
}

fn long_text() -> String {
    "x".repeat(900_000)
}

#[test]
fn a_long_call_arrives_whole() {
    let bus = FakeBus::start();
    let result = call_with_long_text(&bus, Duration::from_secs(10));
    let mut peer = bus.accept();
    let call = peer.take_call();
    assert!(call.values == [Value::Text(long_text())]);
    peer.answer(&Body::new());
    result
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .unwrap();
}

#[test]
fn a_bus_that_does_not_read_is_given_up() {
    let bus = FakeBus::start();
    let result = call_with_long_text(&bus, Duration::from_millis(100));
    let _peer = bus.accept();
    let result = result.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(result.unwrap_err().kind(), ErrorKind::TimedOut);
}

/// Connect in the background to a bus that answers the first line with this.
fn turned_away(answer: &str) -> ErrorKind {
    let bus = FakeBus::start();
    let address = bus.address();
    thread::scope(|scope| {
        let client = scope.spawn(|| Connection::open(&address, patience()).map(drop));
        bus.turn_away(answer);
        client.join().unwrap().unwrap_err().kind()
    })
}

#[test]
fn a_bus_can_refuse_the_user() {
    let kind = turned_away("REJECTED EXTERNAL\r\n");
    assert_eq!(kind, ErrorKind::PermissionDenied);
}

#[test]
fn a_line_without_an_end_is_not_collected_for_ever() {
    let line = "x".repeat(LONGEST_LINE + 1);
    assert_eq!(turned_away(&line), ErrorKind::InvalidData);
}

#[test]
fn a_message_that_is_too_long_is_skipped() {
    let bus = FakeBus::start();
    let address = bus.address();
    let signal = thread::scope(|scope| {
        let client = scope.spawn(|| {
            let mut connection = Connection::open(&address, patience()).unwrap();
            connection.next_signal(patience()).unwrap()
        });
        let mut peer = bus.accept();
        let too_long = "x".repeat(LONGEST_MESSAGE);
        peer.signal(NAME_OWNER_CHANGED, &Body::new().text(&too_long));
        peer.signal(NAME_OWNER_CHANGED, &Body::new().text("short"));
        client.join().unwrap()
    });
    assert_eq!(signal.values, [Value::Text("short".to_owned())]);
}
