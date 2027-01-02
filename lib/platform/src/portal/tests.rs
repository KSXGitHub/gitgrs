use super::{Portal, PortalError, handle, open_existing, outcome, request_path};
use crate::{
    dbus::{
        Body, Kind, Message, Signal, Value,
        fake::{ANSWERER, FakeBus, Peer},
    },
    options::Environment,
};
use pretty_assertions::assert_eq;
use rustix::fs::{CWD, Mode, mkfifoat};
use std::{
    io::Read,
    thread::{self, JoinHandle},
};
use tempfile::tempdir;

fn message(kind: Kind, error_name: &str, values: Vec<Value>) -> Message {
    Message {
        kind,
        sender: String::new(),
        path: String::new(),
        interface: String::new(),
        member: String::new(),
        error_name: error_name.to_owned(),
        reply_serial: Some(1),
        values,
    }
}

fn text(text: &str) -> Value {
    Value::Text(text.to_owned())
}

/// <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Request.html>
#[test]
fn a_request_is_named_after_the_connection_and_the_token() {
    let expected = "/org/freedesktop/portal/desktop/request/1_42/gitgrs";
    assert_eq!(request_path(":1.42"), expected);
}

#[test]
fn the_answer_names_the_request_or_the_reason() {
    let reply = message(Kind::Return, "", vec![text("/request")]);
    assert_eq!(handle(&reply).unwrap(), "/request");

    let unknown = "org.freedesktop.DBus.Error.ServiceUnknown";
    let absent = message(
        Kind::Error,
        unknown,
        vec![text("The name was not provided")],
    );
    assert!(matches!(handle(&absent), Err(PortalError::NoPortal)));

    let denied = "org.freedesktop.portal.Error.NotAllowed";
    let refused = message(Kind::Error, denied, vec![text("Not allowed")]);
    assert_eq!(
        handle(&refused).unwrap_err().to_string(),
        "The desktop refused to open it: Not allowed",
    );

    let mute = message(Kind::Error, denied, Vec::new());
    assert!(matches!(handle(&mute), Err(PortalError::Failed)));
    assert!(matches!(
        handle(&message(Kind::Return, "", Vec::new())),
        Err(PortalError::Failed),
    ));
}

#[test]
fn a_user_who_changes_their_mind_is_no_failure() {
    let response = |values| outcome(&message(Kind::Signal, "", values));
    response(vec![Value::U32(0)]).unwrap();
    response(vec![Value::U32(1)]).unwrap();
    response(vec![Value::U32(2)]).unwrap_err();
    response(Vec::new()).unwrap_err();
}

#[test]
fn files_and_directories_open() {
    let directory = tempdir().unwrap();
    open_existing(directory.path()).unwrap();
    let file = directory.path().join("file");
    std::fs::write(&file, "text").unwrap();
    open_existing(&file).unwrap();
    open_existing(&directory.path().join("absent")).unwrap_err();
}

/// To open a pipe is to wait for the other end.
#[test]
fn a_pipe_is_refused_rather_than_waited_for() {
    let directory = tempdir().unwrap();
    let pipe = directory.path().join("pipe");
    mkfifoat(CWD, &pipe, Mode::RUSR | Mode::WUSR).unwrap();
    open_existing(&pipe).unwrap_err();
}

const REQUEST: &str = "/org/freedesktop/portal/desktop/request/1_5/gitgrs";

fn in_background<Output: Send + 'static>(
    job: impl FnOnce() -> Output + Send + 'static,
) -> JoinHandle<Output> {
    thread::Builder::new().spawn(job).unwrap()
}

fn portal(bus: &FakeBus) -> Portal {
    let environment = Environment {
        session_bus: Some(bus.address()),
        ..Environment::default()
    };
    Portal::new(&environment).for_window("x11:2a".to_owned())
}

/// Accept the call that opens something, and tell later how it went. Before that, tell
/// the opposite in the name of others.
fn answer(peer: &mut Peer, response: u32) -> Message {
    assert_eq!(peer.take_call().member, "AddMatch");
    peer.answer(&Body::new());
    let call = peer.take_call();
    peer.answer(&Body::new().text(REQUEST));
    let signal = Signal {
        sender: ANSWERER,
        path: REQUEST,
        interface: "org.freedesktop.portal.Request",
        member: "Response",
    };
    let others = [
        Signal {
            sender: ":1.66",
            ..signal
        },
        Signal {
            path: "/elsewhere",
            ..signal
        },
    ];
    let opposite = match response {
        0 => 2,
        _ => 0,
    };
    for other in others {
        peer.signal(other, &Body::new().number(opposite).options(&[]));
    }
    peer.signal(signal, &Body::new().number(response).options(&[]));
    call
}

#[test]
fn a_link_is_opened_through_the_portal() {
    let bus = FakeBus::start();
    let portal = portal(&bus);
    let opener = in_background(move || portal.open_uri("https://example.org/"));
    let call = answer(&mut bus.accept(), 0);
    opener.join().unwrap().unwrap();
    assert_eq!(
        (call.member.as_str(), call.path.as_str()),
        ("OpenURI", super::OBJECT),
    );
    let token = Value::Structure(vec![text("handle_token"), text("gitgrs")]);
    let expected = [
        text("x11:2a"),
        text("https://example.org/"),
        Value::Array(vec![token]),
    ];
    assert_eq!(call.values, expected);
}

#[test]
fn a_portal_that_gives_up_is_reported() {
    let bus = FakeBus::start();
    let portal = portal(&bus);
    let opener = in_background(move || portal.open_uri("https://example.org/"));
    answer(&mut bus.accept(), 2);
    let result = opener.join().unwrap();
    assert!(matches!(result, Err(PortalError::Failed)), "{result:?}");
}

/// The portal may run where the path means something else, so it gets the open file.
#[test]
fn a_file_is_handed_over_open() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("notes.txt");
    std::fs::write(&path, "the content").unwrap();
    let bus = FakeBus::start();
    let portal = portal(&bus);
    let opener = in_background(move || portal.open_file(&path));
    let mut peer = bus.accept();
    let call = answer(&mut peer, 0);
    opener.join().unwrap().unwrap();
    assert_eq!(call.member, "OpenFile");
    let mut content = String::new();
    let mut files = peer.take_files();
    files[0].read_to_string(&mut content).unwrap();
    assert_eq!((files.len(), content.as_str()), (1, "the content"));
}

/// Otherwise the desktop would open the file instead of showing where it is.
#[test]
fn a_file_is_shown_in_its_directory() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("notes.txt");
    std::fs::write(&path, "the content").unwrap();
    let bus = FakeBus::start();
    let portal = portal(&bus);
    let opener = in_background(move || portal.open_directory(&path));
    let call = answer(&mut bus.accept(), 0);
    opener.join().unwrap().unwrap();
    assert_eq!(call.member, "OpenDirectory");
}

#[test]
fn a_session_without_a_bus_has_no_portal() {
    let portal = Portal::new(&Environment::default());
    let result = portal.open_uri("https://example.org/");
    assert!(matches!(result, Err(PortalError::NoPortal)), "{result:?}");
}
