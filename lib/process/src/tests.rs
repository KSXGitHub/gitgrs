use super::{
    CHUNK_BYTES, Ending, Group, OUTPUT_LIMIT, are_programs_printing, forget_repository, run,
    wait_for_programs,
};
use command_extra::CommandExtra;
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use std::{
    fs, io,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

fn shell(script: &str) -> Command {
    Command::new("sh").with_args(["-c", script])
}

fn output(script: &str, input: &[u8]) -> (bool, String) {
    match run(&mut shell(script), input.to_owned(), &Cancel::default()).unwrap() {
        Ending::Exited { status, output } => (status.success(), output),
        ending => panic!("{ending:?}"),
    }
}

#[test]
fn the_output_holds_both_streams_in_the_order_of_writing() {
    let script = "echo one; echo two >&2; echo three; exit 3";
    assert_eq!(output(script, b""), (false, "one\ntwo\nthree\n".to_owned()));
}

#[test]
fn output_that_is_no_utf8_is_still_shown() {
    assert_eq!(output(r"printf 'a\377b'", b""), (true, "a�b".to_owned()));
}

#[test]
fn more_output_and_input_than_a_pipe_holds_does_not_block() {
    let input = vec![b'x'; 300_000];
    let (is_success, text) = output("yes | head -c 300000; wc -c", &input);
    assert!(is_success);
    assert!(text.ends_with("300000\n"));
    assert!(text.len() > 300_000);
}

#[test]
fn a_program_need_not_read_its_input() {
    let input = vec![b'x'; 300_000];
    assert_eq!(output("echo done", &input), (true, "done\n".to_owned()));
}

#[test]
fn what_goes_over_the_limit_is_read_and_dropped() {
    let (is_success, text) = output("yes | head -c 3000000", b"");
    assert!(is_success);
    let most = OUTPUT_LIMIT + CHUNK_BYTES;
    assert!((OUTPUT_LIMIT..most).contains(&text.len()), "{}", text.len());
}

/// As from a process that the program left running.
#[test]
fn output_that_arrives_after_the_end_is_not_lost() {
    let mut leader = Command::new("true").spawn().unwrap();
    leader.wait().unwrap();
    let mut group = Group {
        leader,
        is_running: true,
    };
    let (sender, chunks) = mpsc::channel();
    for chunk in ["early\n", "late\n"] {
        sender.send(chunk.into()).unwrap();
    }
    drop(sender);
    let ending = group.watch(&chunks, &Cancel::default());
    assert!(
        matches!(&ending, Ok(Ending::Exited { output, .. }) if output == "early\nlate\n"),
        "{ending:?}",
    );
}

/// It goes on until its directory is gone.
#[test]
fn a_process_that_is_left_running_does_not_delay_the_end() {
    let directory = Fixture::empty_directory();
    let script = format!(
        "echo done; while test -e {}; do sleep 0.05; done &",
        directory.path().display(),
    );
    let started = Instant::now();
    assert_eq!(output(&script, b""), (true, "done\n".to_owned()));
    assert!(started.elapsed() < Duration::from_secs(10));
}

/// Run a script, and cancel it as soon as it has written the file `started`.
fn cancel_once_started(script: &str, directory: &Fixture) {
    let cancel = Cancel::default();
    let mark = directory.join("started");
    let ending = thread::scope(|scope| {
        scope.spawn(|| {
            while !mark.exists() {
                thread::sleep(Duration::from_millis(5));
            }
            cancel.cancel();
        });
        run(&mut shell(script), Vec::new(), &cancel)
    });
    assert!(matches!(ending, Ok(Ending::Cancelled)));
}

/// The whole group is asked to end. The inner program says that it has started, because a
/// process that the outer one has just forked would still run the trap.
#[test]
fn cancelling_ends_the_program_and_what_it_started() {
    let directory = Fixture::empty_directory();
    let script = format!(
        "trap 'echo ended > {0}/ended' TERM; sh -c 'echo > {0}/started; exec sleep 20'",
        directory.path().display(),
    );
    let started = Instant::now();
    cancel_once_started(&script, &directory);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(directory.read("ended"), b"ended\n");
}

#[test]
fn cancelling_ends_a_program_that_ignores_it_and_outlives_the_one_that_started_it() {
    let directory = Fixture::empty_directory();
    let script = format!(
        "cd {} && trap exit TERM; \
        (trap '' TERM; touch started; while touch beat; test -e started; do sleep 0.02; done) & \
        wait",
        directory.path().display(),
    );
    cancel_once_started(&script, &directory);
    fs::remove_file(directory.join("beat")).unwrap();
    thread::sleep(Duration::from_millis(200));
    assert!(!directory.join("beat").exists());
}

/// The kernel sends such a signal to every process of the group, and so does this.
#[test]
fn a_program_that_asks_on_the_terminal_is_ended() {
    for signal in ["TTIN", "TTOU"] {
        let directory = Fixture::empty_directory();
        let script = format!(
            "trap 'echo ended > {}/ended; exit' TERM; kill -{signal} 0; echo resumed",
            directory.path().display(),
        );
        let ending = run(&mut shell(&script), Vec::new(), &Cancel::default());
        assert!(matches!(ending, Ok(Ending::AskedOnTerminal)), "{ending:?}");
        assert_eq!(directory.read("ended"), b"ended\n");
    }
}

#[test]
fn a_program_that_does_not_exist_is_an_error() {
    let outcome = run(
        &mut Command::new("/nonexistent/program"),
        Vec::new(),
        &Cancel::default(),
    );
    assert_eq!(outcome.unwrap_err().kind(), io::ErrorKind::NotFound);
}

#[test]
fn a_program_does_not_inherit_another_repository() {
    let mut command = shell(r#"echo "[$GIT_DIR$GIT_INDEX_FILE]""#)
        .with_env("GIT_DIR", "/elsewhere")
        .with_env("GIT_INDEX_FILE", "/elsewhere/index");
    forget_repository(&mut command);
    let ending = run(&mut command, Vec::new(), &Cancel::default()).unwrap();
    assert!(matches!(ending, Ending::Exited { output, .. } if output == "[]\n"));
}

#[test]
fn a_program_does_not_inherit_what_brought_this_one_to_the_front() {
    let mut command = shell(r#"echo "[$DESKTOP_STARTUP_ID$XDG_ACTIVATION_TOKEN]""#)
        .with_env("DESKTOP_STARTUP_ID", "used")
        .with_env("XDG_ACTIVATION_TOKEN", "used");
    let ending = run(&mut command, Vec::new(), &Cancel::default()).unwrap();
    assert!(matches!(ending, Ending::Exited { output, .. } if output == "[]\n"));
}

/// A reader that leaves after the first line would let the second one end the program.
#[test]
fn what_is_left_running_can_print_and_be_waited_for() {
    let directory = Fixture::empty_directory();
    let script = format!(
        "cd {} && (until test -e go; do sleep 0.01; done; echo one; sleep 0.1; echo two; touch saved) &",
        directory.path().display(),
    );
    assert_eq!(output(&script, b""), (true, String::new()));
    assert!(are_programs_printing());
    directory.write("go", "");
    wait_for_programs();
    assert!(directory.join("saved").exists());
}
