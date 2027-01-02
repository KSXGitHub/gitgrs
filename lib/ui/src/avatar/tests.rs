use super::{find_in, initials};
use crate::testing::{
    Stage,
    pictures::{RED, png},
};
use egui::{Key, Modifiers};
use gitgrs_avatar::{AvatarKey, Avatars};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{fs, net::TcpListener, sync::mpsc, thread, time::Duration};

/// Blue, green, red and alpha.
const RED_PIXEL: [u8; 4] = [0, 0, RED[0], 255];

#[test]
fn initials_are_those_of_the_first_and_the_last_name() {
    assert_eq!(initials("Ada King Lovelace"), "AL");
    assert_eq!(initials("khải"), "K");
    assert_eq!(initials("(bot) ß"), "BSS");
    assert_eq!(initials("  "), "");
}

/// A commit by A U Thor, in a window that would ask `server` for their picture.
fn shown(server: String) -> (Fixture, Stage) {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let mut stage = Stage::open(&fixture);
    let directory = stage.home.join("avatars");
    fs::create_dir(&directory).expect("make a directory");
    find_in(&stage.context, Avatars::new(server, directory));
    stage.wait_for("Begin");
    stage.wait_for("AT");
    (fixture, stage)
}

fn allow(stage: &Stage) {
    let preferences = &stage.files.preferences;
    preferences.update(|preferences| preferences.interface.use_gravatar = true);
}

#[test]
fn nothing_is_asked_for_unless_the_user_allows_it() {
    let server = TcpListener::bind("127.0.0.1:0").expect("listen");
    server.set_nonblocking(true).expect("do not wait");
    let address = server.local_addr().expect("name the server");
    let (_fixture, mut stage) = shown(format!("http://{address}"));
    let mut is_asked = || {
        (0..40).any(|_| {
            stage.frame();
            thread::sleep(Duration::from_millis(5));
            server.accept().is_ok()
        })
    };
    assert!(!is_asked());
    allow(&stage);
    stage.wait_until("the question", |_| server.accept().is_ok());
}

#[test]
fn a_picture_takes_the_place_of_the_initials() {
    let (_fixture, mut stage) = shown("http://127.0.0.1:1".to_owned());
    let key = AvatarKey::of("author@example.com").expect("name a picture");
    let picture = png(600, 600, RED);
    fs::write(stage.home.join(format!("avatars/{key}")), picture).expect("write a copy");
    allow(&stage);
    stage.wait_until("the picture", |stage| stage.find_all("AT").is_empty());
    stage.settled_picture("avatar");
    let [corner, middle] = [[264, 67], [288, 91]];
    assert_eq!(stage.pixel(middle), RED_PIXEL);
    assert_ne!(stage.pixel(corner), RED_PIXEL, "it is round");
}

#[test]
fn what_is_no_picture_leaves_the_initials() {
    let (_fixture, mut stage) = shown("http://127.0.0.1:1".to_owned());
    let key = AvatarKey::of("author@example.com").expect("name a picture");
    fs::write(stage.home.join(format!("avatars/{key}")), "text").expect("write a copy");
    allow(&stage);
    for _ in 0..40 {
        stage.frame();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(stage.shows("AT"));
}

/// The server would learn every beginning of it otherwise.
#[test]
fn an_address_is_not_looked_up_while_it_is_written() {
    let server = TcpListener::bind("127.0.0.1:0").expect("listen");
    server.set_nonblocking(true).expect("do not wait");
    let address = server.local_addr().expect("name the server");
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    fixture.write("file", "2");
    fixture.git(["add", "file"]);
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("Staged (1)");
    stage.key(Modifiers::COMMAND, Key::Enter);
    stage.wait_for("Change author");
    stage.click("Change author");
    stage.wait_for("Author name");
    let directory = stage.home.join("avatars");
    let avatars = Avatars::new(format!("http://{address}"), directory);
    find_in(&stage.context, avatars);
    allow(&stage);
    for _ in 0..40 {
        stage.frame();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(server.accept().is_err());
}

#[test]
fn a_server_that_does_not_answer_holds_up_nothing_else() {
    let server = TcpListener::bind("127.0.0.1:0").expect("listen");
    let address = server.local_addr().expect("name the server");
    let fixture = Fixture::new();
    for name in ["one", "two", "three"] {
        fixture.git(["config", "user.email", &format!("{name}@example.com")]);
        let author = format!("--author={name} <{name}@example.com>");
        fixture.git(["commit", "--quiet", "--allow-empty", "-m", name, &author]);
    }
    let mut stage = Stage::open(&fixture);
    let directory = stage.home.join("avatars");
    let avatars = Avatars::new(format!("http://{address}"), directory);
    find_in(&stage.context, avatars);
    allow(&stage);
    stage.wait_for("three");
    for name in ["three", "two", "one"] {
        stage.click(name);
        stage.wait_for(&format!("{name}@example.com"));
        stage.frame();
    }
    let (sender, answer) = mpsc::channel();
    stage.act(|env| {
        let job = move |_: &_, _: &_| sender.send(());
        let _job = env.background.spawn(job);
        answer
            .recv_timeout(Duration::from_secs(5))
            .expect("the job runs at once");
    });
}

#[test]
fn an_author_with_the_private_address_of_a_forge_has_a_picture() {
    let fixture = Fixture::new();
    fixture.git(["config", "user.email", "7+ada@users.noreply.github.com"]);
    let author = "--author=Ada Lovelace <7+ada@users.noreply.github.com>";
    fixture.git(["commit", "--quiet", "--allow-empty", "-m", "Begin", author]);
    let mut stage = Stage::open(&fixture);
    let directory = stage.home.join("avatars");
    fs::create_dir(&directory).expect("make a directory");
    fs::write(directory.join("github-number-7"), png(128, 128, RED)).expect("write a copy");
    find_in(
        &stage.context,
        Avatars::new("http://127.0.0.1:1".to_owned(), directory),
    );
    stage.wait_for("Begin");
    stage.wait_for("AL");
    allow(&stage);
    stage.wait_until("the picture", |stage| stage.find_all("AL").is_empty());
}
