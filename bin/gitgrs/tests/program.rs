//! The program as the user starts it.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test fails by panicking"
)]

use command_extra::CommandExtra;
use gitgrs_fixture::{Fixture, XServer};
use pretty_assertions::assert_eq;
use rustix::{
    fs::{Mode, OFlags, open},
    io::{FdFlags, fcntl_setfd},
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    os::{fd::AsRawFd, unix::fs::symlink},
    path::Path,
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{
            AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt, EventMask, InputFocus,
            KEY_PRESS_EVENT, KEY_RELEASE_EVENT, Window,
        },
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

const PATIENCE: Duration = Duration::from_secs(30);

/// The program, for a user whose home directory is `home` and who has no display.
fn gitgrs(home: &Path) -> Command {
    Command::new(env!("CARGO_BIN_EXE_gitgrs"))
        .with_no_env()
        .with_env("HOME", home)
        .with_current_dir(home)
        .with_stdin(Stdio::null())
}

/// Whether it succeeded, and what it printed.
fn run(mut command: Command) -> (bool, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = command.output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (status.success(), text(stdout), text(stderr))
}

#[test]
fn without_a_display_it_says_so() {
    let home = Fixture::empty_directory();
    let (is_success, stdout, stderr) = run(gitgrs(home.path()));
    assert!(!is_success);
    assert_eq!(stdout, "");
    assert!(
        stderr.starts_with("gitgrs: There is no display"),
        "{stderr}",
    );
}

#[test]
fn a_path_without_a_repository_is_named() {
    let home = Fixture::empty_directory();
    let path = home.join("gone");
    let (is_success, _, stderr) = run(gitgrs(home.path()).with_arg(&path));
    assert!(!is_success);
    let (named, rest) = stderr.split_once('\n').unwrap();
    let expected = format!("gitgrs: {}: ", path.display());
    assert!(named.starts_with(&expected), "{stderr}");
    // It is no terminal, so a window is tried as well.
    assert!(rest.starts_with("gitgrs: There is no display"), "{stderr}");
}

#[test]
fn in_a_terminal_a_path_without_a_repository_needs_no_window() {
    let home = Fixture::empty_directory();
    let path = home.join("gone");
    let (mut terminal, stderr) = terminal();
    // The command holds its end of the terminal until it is dropped.
    let status = gitgrs(home.path())
        .with_arg(&path)
        .with_stderr(stderr.into())
        .status()
        .unwrap();
    assert!(!status.success());
    let mut printed = Vec::new();
    // Once nobody writes to a terminal any more, reading from it fails after the last byte.
    let _ = terminal.read_to_end(&mut printed);
    let printed = String::from_utf8(printed).unwrap();
    let expected = format!("gitgrs: {}: ", path.display());
    assert!(printed.starts_with(&expected), "{printed}");
    assert_eq!(printed.lines().count(), 1, "{printed}");
}

/// A terminal, and the end of it that a program prints to.
fn terminal() -> (File, File) {
    let terminal = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&terminal).unwrap();
    unlockpt(&terminal).unwrap();
    let name = ptsname(&terminal, Vec::new()).unwrap();
    let flags = OFlags::RDWR | OFlags::NOCTTY;
    let end = open(name, flags, Mode::empty()).unwrap();
    (terminal.into(), end.into())
}

/// A file manager starts it like that.
#[test]
fn without_a_terminal_a_window_shows_that_there_is_no_repository() {
    let Some(server) = XServer::start() else {
        return;
    };
    let home = Fixture::empty_directory();
    let mut program = gitgrs(home.path())
        .with_env("DISPLAY", server.display())
        .with_arg(home.join("gone"))
        .with_stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (connection, _) = RustConnection::connect(Some(server.display())).unwrap();
    close(&connection, wait_for_window(&connection, ""));
    assert!(!program.wait().unwrap().success());
}

#[test]
fn a_repository_can_be_named_by_the_environment() {
    let home = Fixture::empty_directory();
    let path = home.join("gone");
    let named = |path: &Path| run(gitgrs(home.path()).with_env("GIT_DIR", path)).2;
    let expected = format!("gitgrs: {}: ", path.display());
    let stderr = named(&path);
    assert!(stderr.starts_with(&expected), "{stderr}");
    let stderr = named(Path::new(""));
    assert!(
        stderr.starts_with("gitgrs: There is no display"),
        "{stderr}",
    );
}

#[test]
fn a_new_repository_is_named() {
    let home = Fixture::empty_directory();
    let command = gitgrs(home.path()).with_args(["--init", "new"]);
    let (_, stdout, _) = run(command);
    let path = home.join("new");
    let expected = format!("Created an empty repository in {}\n", path.display());
    assert_eq!(stdout, expected);
    assert!(path.join(".git/HEAD").exists());
}

#[test]
fn a_mistake_in_the_options_is_a_failure_and_the_help_is_none() {
    let home = Fixture::empty_directory();
    for (arguments, code) in [
        (&["--nonsense"][..], 1),
        (&["--commit", "--activity", "history"], 1),
        (&["--help"], 0),
        (&["--version"], 0),
    ] {
        let output = gitgrs(home.path()).with_args(arguments).output().unwrap();
        assert_eq!(output.status.code(), Some(code), "{arguments:?}");
        assert_eq!(output.stderr.is_empty(), code == 0, "{arguments:?}");
    }
}

#[test]
fn an_unknown_activity_is_named() {
    let home = Fixture::empty_directory();
    let (_, _, stderr) = run(gitgrs(home.path()).with_args(["--activity", "dance"]));
    let expected = "gitgrs: There is no activity called dance\n";
    assert!(stderr.starts_with(expected), "{stderr}");
}

/// A program that prints to a pipe that nobody reads would otherwise panic.
#[test]
fn nobody_has_to_read_what_it_prints() {
    let home = Fixture::empty_directory();
    let full = || Stdio::from(File::options().write(true).open("/dev/full").unwrap());
    let status = gitgrs(home.path())
        .with_args(["--init", "new"])
        .with_stdout(full())
        .with_stderr(full())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));
    assert!(home.join("new/.git/HEAD").exists());
}

/// The windows at the top of the screen that have a title, with it.
fn windows(connection: &RustConnection) -> Vec<(Window, String)> {
    let root = connection.setup().roots[0].root;
    let tree = connection.query_tree(root).unwrap().reply().unwrap();
    let title = |window| {
        let name = AtomEnum::WM_NAME;
        let cookie = connection.get_property(false, window, name, AtomEnum::ANY, 0, 1024);
        let title = cookie.unwrap().reply().ok()?.value;
        let title = String::from_utf8_lossy(&title).into_owned();
        (!title.is_empty()).then_some((window, title))
    };
    tree.children.into_iter().filter_map(title).collect()
}

/// Ask a window to close, as a window manager does.
fn close(connection: &RustConnection, window: Window) {
    let atom = |name: &[u8]| {
        let cookie = connection.intern_atom(false, name).unwrap();
        cookie.reply().unwrap().atom
    };
    let data = [atom(b"WM_DELETE_WINDOW"), 0, 0, 0, 0];
    let message = ClientMessageEvent::new(32, window, atom(b"WM_PROTOCOLS"), data);
    connection
        .send_event(false, window, EventMask::NO_EVENT, message)
        .unwrap();
    connection.flush().unwrap();
}

/// Press and release a key that a window has the focus for.
fn press(connection: &RustConnection, window: Window, symbol: u32) {
    let setup = connection.setup();
    let first = setup.min_keycode;
    let count = setup.max_keycode - first + 1;
    let keys = connection.get_keyboard_mapping(first, count).unwrap();
    let keys = keys.reply().unwrap();
    let per_key = usize::from(keys.keysyms_per_keycode);
    let mut symbols = keys.keysyms.chunks_exact(per_key);
    let index = symbols.position(|symbols| symbols[0] == symbol).unwrap();
    let key = first + u8::try_from(index).unwrap();
    connection
        .set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)
        .unwrap();
    for event in [KEY_PRESS_EVENT, KEY_RELEASE_EVENT] {
        connection
            .xtest_fake_input(event, key, 0, x11rb::NONE, 0, 0, 0)
            .unwrap();
    }
    connection.flush().unwrap();
}

/// What a program prints goes to this one, and without a reader it would be ended.
#[test]
fn a_program_that_outlives_the_last_window_can_still_print() {
    for can_save in [true, false] {
        let Some(server) = XServer::start() else {
            return;
        };
        outlive_the_window(&server, can_save);
    }
}

/// Wait for a window whose title has `name` in it.
fn wait_for_window(connection: &RustConnection, name: &str) -> Window {
    let start = Instant::now();
    loop {
        let mut windows = windows(connection).into_iter();
        if let Some((window, _)) = windows.find(|(_, title)| title.contains(name)) {
            return window;
        }
        assert!(start.elapsed() < PATIENCE, "no window appears");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Whether the programs that `process` starts have its descriptor `number` as well.
fn is_inherited(process: u32, number: i32) -> bool {
    const CLOSED: u32 = 0o2_000_000;
    let text = fs::read_to_string(format!("/proc/{process}/fdinfo/{number}")).unwrap();
    let flags = text.lines().find_map(|line| line.strip_prefix("flags:"));
    u32::from_str_radix(flags.unwrap().trim(), 8).unwrap() & CLOSED == 0
}

/// While a program has the descriptors, the AppImage stays mounted.
#[test]
fn what_an_appimage_gives_it_is_not_inherited() {
    let Some(server) = XServer::start() else {
        return;
    };
    let home = Fixture::empty_directory();
    let fixture = Fixture::new();
    let name = fixture.path().file_name().unwrap().to_str().unwrap();
    let opened = File::open("/dev/null").unwrap();
    fcntl_setfd(&opened, FdFlags::empty()).unwrap();
    let mut program = gitgrs(home.path())
        .with_env("DISPLAY", server.display())
        .with_env("APPIMAGE", "/gitgrs.AppImage")
        .with_env("ARGV0", "./gitgrs.AppImage")
        .with_arg(fixture.path())
        .spawn()
        .unwrap();
    let (connection, _) = RustConnection::connect(Some(server.display())).unwrap();
    let window = wait_for_window(&connection, name);
    let variables = fs::read(format!("/proc/{}/environ", program.id())).unwrap();
    let variables = String::from_utf8(variables).unwrap();
    let is_inherited = is_inherited(program.id(), opened.as_raw_fd());
    close(&connection, window);
    assert!(program.wait().unwrap().success());
    let mut names: Vec<_> = variables
        .split_terminator('\0')
        .map(|variable| variable.split_once('=').unwrap().0)
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["DISPLAY", "HOME"]);
    assert!(!is_inherited);
}

/// Close the window while an action runs, and let that go on. `can_save` says whether there
/// is a place for the size of the window.
fn outlive_the_window(server: &XServer, can_save: bool) {
    const F7: u32 = 0xffc4;
    let home = Fixture::empty_directory();
    if !can_save {
        fs::create_dir(home.join(".local")).unwrap();
        symlink("/nonexistent/directory", home.join(".local/state")).unwrap();
    }
    let fixture = Fixture::new();
    fixture.commit_file("file", "", "Begin");
    let script = "touch began; while test -e began -a ! -e go; do sleep 0.01; done; echo warning >&2; touch saved";
    let name = "gitg.actions.global.edit";
    for (key, value) in [
        ("name", "Edit"),
        ("available", "true"),
        ("shortcut", "F7"),
        ("command", &format!("sh -c '{script}'")),
    ] {
        fixture.git(["config", &format!("{name}.{key}"), value]);
    }
    let mut program = gitgrs(home.path())
        .with_env("DISPLAY", server.display())
        .with_env("PATH", env!("PATH"))
        .with_arg(fixture.path())
        .with_stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (connection, _) = RustConnection::connect(Some(server.display())).unwrap();
    let start = Instant::now();
    let window = || windows(&connection).first().map(|(window, _)| *window);
    while !fixture.join("began").exists() {
        assert!(start.elapsed() < PATIENCE, "the action does not run");
        if let Some(window) = window() {
            press(&connection, window, F7);
        }
        thread::sleep(Duration::from_millis(100));
    }
    close(&connection, window().unwrap());
    let mut complaints = BufReader::new(program.stderr.take().unwrap()).lines();
    let reason = complaints.find(|line| line.as_ref().unwrap().contains("still running"));
    assert!(reason.is_some(), "it ends with the last window");
    fixture.write("go", "");
    assert_eq!(program.wait().unwrap().success(), can_save);
    assert!(fixture.join("saved").exists(), "{can_save}");
}

#[test]
fn a_program_that_is_killed_has_written_the_size_of_its_window() {
    let Some(server) = XServer::start() else {
        return;
    };
    let home = Fixture::empty_directory();
    let mut program = gitgrs(home.path())
        .with_env("DISPLAY", server.display())
        .spawn()
        .unwrap();
    let (connection, _) = RustConnection::connect(Some(server.display())).unwrap();
    let window = wait_for_window(&connection, "");
    let size = ConfigureWindowAux::new().width(801).height(602);
    connection.configure_window(window, &size).unwrap();
    connection.flush().unwrap();
    let start = Instant::now();
    loop {
        let state = fs::read_to_string(home.join(".local/state/gitgrs/window.toml"));
        let state = state.unwrap_or_default();
        if state.contains("width = 801.0") && state.contains("height = 602.0") {
            break;
        }
        assert!(start.elapsed() < PATIENCE, "it is not written: {state}");
        thread::sleep(Duration::from_millis(10));
    }
    program.kill().unwrap();
    program.wait().unwrap();
}

/// The end of a path.
fn name(path: &Path) -> &str {
    path.file_name().unwrap().to_str().unwrap()
}

/// Start the program with variables of git that are relative to `files`, and close its window,
/// which has to show `title`. Returns the list of projects.
fn start_in(files: &Path, git_dir: &Path, argument: Option<&Path>, title: &str) -> Option<String> {
    let server = XServer::start()?;
    let home = Fixture::empty_directory();
    let mut program = gitgrs(home.path())
        .with_env("DISPLAY", server.display())
        .with_env("GIT_DIR", git_dir)
        .with_env("GIT_WORK_TREE", ".")
        .with_args(argument)
        .with_current_dir(files)
        .spawn()
        .unwrap();
    let (connection, _) = RustConnection::connect(Some(server.display())).unwrap();
    let window = wait_for_window(&connection, &format!("{title} - gitgrs"));
    close(&connection, window);
    assert!(program.wait().unwrap().success());
    fs::read_to_string(home.join(".local/share/gitgrs/projects.toml")).ok()
}

/// As `vcsh enter` starts it, with a bare repository whose files lie in another one. A
/// repository that is named does not get those files.
#[test]
fn the_variables_of_git_choose_a_repository_and_its_files() {
    let [outer, named] = [Fixture::new(), Fixture::new()];
    outer.write("files/rc", "");
    let bare = Fixture::empty_directory();
    bare.git(["init", "--quiet", "--bare"]);
    let git_dir = Path::new("../..").join(name(bare.path()));
    for (argument, title, listed) in [
        (None, "files", bare.path()),
        (Some(named.path()), name(named.path()), named.path()),
    ] {
        let Some(projects) = start_in(&outer.join("files"), &git_dir, argument, title) else {
            return;
        };
        assert!(projects.contains(name(listed)), "{projects}");
        assert!(!projects.contains(name(outer.path())), "{projects}");
    }
}

#[test]
fn every_repository_gets_a_window_and_the_last_one_ends_the_program() {
    let Some(server) = XServer::start() else {
        return;
    };
    let home = Fixture::empty_directory();
    let [first, second] = [Fixture::new(), Fixture::new()];
    for fixture in [&first, &second] {
        fixture.commit_file("file", "", "Begin");
    }
    let mut program = gitgrs(home.path())
        .with_env("DISPLAY", server.display())
        .with_args([first.path(), second.path()])
        .spawn()
        .unwrap();
    let (connection, _) = RustConnection::connect(Some(server.display())).unwrap();
    let name = |fixture: &Fixture| {
        let name = fixture.path().file_name().unwrap();
        name.to_str().unwrap().to_owned()
    };
    let start = Instant::now();
    for fixture in [&first, &second] {
        let window = wait_for_window(&connection, &name(fixture));
        assert!(program.try_wait().unwrap().is_none(), "it ends too early");
        close(&connection, window);
    }
    while program.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < PATIENCE, "it does not end");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(program.wait().unwrap().success());
    let projects = fs::read_to_string(home.join(".local/share/gitgrs/projects.toml"));
    for fixture in [&first, &second] {
        assert!(
            projects.as_ref().unwrap().contains(&name(fixture)),
            "{projects:?}",
        );
    }
}
