#![allow(
    clippy::panic_in_result_fn,
    reason = "a window of a test fails by panicking"
)]

use super::{Problem, Screen, Seat, WindowError, Windows};
use gitgrs_settings::Files;
use gitgrs_ui::Start;
use pretty_assertions::assert_eq;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};

const PATIENCE: Duration = Duration::from_secs(20);

/// What another window does to one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Call {
    Wake,
    Raise,
}

type Handle = Sender<Call>;

/// Show the windows on a screen where each of them does what its repository is called.
fn run<Sys: Screen>(names: &[&str]) -> (TempDir, Arc<Files>, Vec<WindowError>) {
    let directory = tempdir().unwrap();
    let files = Arc::new(Files::in_directory(directory.path()).0);
    let starts = names.iter().map(|name| start(name)).collect();
    let problems = vec![problem()];
    let failures = Windows::<Sys>::new(Arc::clone(&files), problems).run(starts);
    (directory, files, failures)
}

fn problem() -> Problem {
    Problem {
        title: "Bad".to_owned(),
        text: "news".to_owned(),
    }
}

fn start(name: &str) -> Start {
    Start {
        repository: Some(name.into()),
        ..Start::default()
    }
}

fn name(start: &Start) -> &str {
    let path = start.repository.as_deref();
    path.and_then(|path| path.to_str()).unwrap_or_default()
}

/// Take the seat, and return what hears the calls of the others.
fn sit(seat: &Seat<Handle>) -> Receiver<Call> {
    let (handle, calls) = channel();
    seat.take(handle);
    calls
}

macro_rules! calls_go_through {
    () => {
        type Handle = Handle;

        fn wake(window: &Handle) {
            let _ = window.send(Call::Wake);
        }

        fn raise(window: &Handle) {
            let _ = window.send(Call::Raise);
        }
    };
}

#[test]
fn the_program_ends_with_the_last_window() {
    struct Shared;
    impl Screen for Shared {
        calls_go_through!();

        fn show(start: Start, seat: Seat<Handle>) -> Result<(), WindowError> {
            if name(&start) == "first" {
                assert_eq!(seat.problems, [problem()]);
                seat.open(Start::on("third".into()));
            } else {
                assert_eq!(seat.problems, []);
            }
            let path = PathBuf::from(format!("/{}", name(&start)));
            seat.files
                .projects
                .update(move |projects| projects.touch(&path, 0));
            Ok(())
        }
    }
    let (_directory, files, failures) = run::<Shared>(&["first", "second"]);
    assert!(failures.is_empty(), "{failures:?}");
    let projects = files.projects.get();
    let mut names: Vec<_> = projects
        .by_recency()
        .into_iter()
        .map(|project| project.path.0.clone())
        .collect();
    names.sort();
    assert_eq!(names, ["/first", "/second", "/third"].map(PathBuf::from));
}

#[test]
fn a_repository_that_a_window_shows_is_brought_to_the_front() {
    struct Jealous;
    impl Screen for Jealous {
        calls_go_through!();

        fn show(start: Start, seat: Seat<Handle>) -> Result<(), WindowError> {
            assert_eq!(name(&start), "first", "another window opens");
            let calls = sit(&seat);
            seat.open(Start::on("first".into()));
            assert_eq!(calls.recv_timeout(PATIENCE), Ok(Call::Raise));
            seat.shows(Some("second".into()));
            seat.open(Start::on("second".into()));
            assert_eq!(calls.recv_timeout(PATIENCE), Ok(Call::Raise));
            Ok(())
        }
    }
    let (.., failures) = run::<Jealous>(&["first"]);
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn every_window_is_told_to_close() {
    struct Patient;
    impl Screen for Patient {
        calls_go_through!();

        fn show(start: Start, seat: Seat<Handle>) -> Result<(), WindowError> {
            let calls = sit(&seat);
            if name(&start) == "second" {
                assert!(!seat.is_quitting());
                seat.quit();
            }
            assert_eq!(calls.recv_timeout(PATIENCE), Ok(Call::Wake));
            assert!(seat.is_quitting());
            Ok(())
        }
    }
    let (.., failures) = run::<Patient>(&["first", "second"]);
    assert!(failures.is_empty(), "{failures:?}");
}

/// It may be slow to appear, and nobody could wake it before.
#[test]
fn a_window_that_appears_while_the_others_close_is_told_as_well() {
    struct Late;
    impl Screen for Late {
        calls_go_through!();

        fn show(start: Start, seat: Seat<Handle>) -> Result<(), WindowError> {
            let begin = Instant::now();
            if name(&start) == "first" {
                seat.quit();
            }
            while !seat.is_quitting() {
                assert!(begin.elapsed() < PATIENCE, "nobody quits");
                thread::yield_now();
            }
            let calls = sit(&seat);
            assert_eq!(calls.recv_timeout(PATIENCE), Ok(Call::Wake));
            Ok(())
        }
    }
    let (.., failures) = run::<Late>(&["first", "second"]);
    assert!(failures.is_empty(), "{failures:?}");
}

/// The other windows stay open, and the program ends all the same.
#[test]
fn a_window_that_panics_is_a_failure() {
    struct Broken;
    impl Screen for Broken {
        calls_go_through!();

        fn show(start: Start, _: Seat<Handle>) -> Result<(), WindowError> {
            match name(&start) {
                "text" => panic!("on purpose"),
                "formatted" => panic!("on purpose, {}", name(&start)),
                _ => Ok(()),
            }
        }
    }
    let (.., failures) = run::<Broken>(&["text", "fine", "formatted"]);
    let mut messages: Vec<_> = failures.iter().map(ToString::to_string).collect();
    messages.sort();
    let expected = ["on purpose", "on purpose, formatted"];
    assert_eq!(
        messages,
        expected.map(|text| format!("a window went wrong: {text}")),
    );
}
