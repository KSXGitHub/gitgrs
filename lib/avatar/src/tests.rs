use crate::{AvatarKey, Avatars, FetchError};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    sync::mpsc::{Receiver, channel},
    thread,
    time::{Duration, SystemTime},
};

/// Answer one request after the other. Returns the address, and what was asked for.
fn serve(answers: Vec<String>) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("listen");
    let address = listener.local_addr().expect("name the server");
    let (sender, requests) = channel();
    let answer_all = move || {
        for answer in answers {
            let (stream, _) = listener.accept().expect("accept a connection");
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let request = lines.next().unwrap_or_default();
            lines.take_while(|line| !line.is_empty()).for_each(drop);
            // The test may have ended.
            let _ = sender.send(request);
            let _ = (&stream).write_all(answer.as_bytes());
        }
    };
    let server = thread::Builder::new().spawn(answer_all);
    server.expect("start the server");
    (format!("http://{address}/avatar"), requests)
}

fn answer(status: &str, body: &str) -> String {
    let length = body.len();
    format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}")
}

fn key() -> AvatarKey {
    AvatarKey::of("ada@example.com").expect("name a picture")
}

fn find(avatars: &Avatars) -> Option<Vec<u8>> {
    let found = avatars.find(&key()).expect("find a picture");
    assert!(found.problem.is_none(), "{:?}", found.problem);
    found.picture
}

fn grow_old(file: &Path, age: Duration) {
    let then = SystemTime::now() - age;
    let file = File::options().write(true).open(file).expect("open it");
    file.set_modified(then).expect("change the time");
}

/// The example is the one in the documentation of the service.
#[test]
fn an_address_has_one_key_however_it_is_written() {
    let key = AvatarKey::of(" MyEmailAddress@example.com ").expect("name a picture");
    assert_eq!(key.to_string(), "0bc83cb571cd1c50ba6f3e8a78ef1346");
    assert_eq!(AvatarKey::of("myemailaddress@example.com"), Some(key));
    assert_eq!(AvatarKey::of("  "), None);
}

#[test]
fn a_picture_is_asked_for_once() {
    let cache = Fixture::empty_directory();
    let (server, requests) = serve(vec![answer("200 OK", "face"), answer("200 OK", "new")]);
    let avatars = Avatars::new(server, cache.join("avatars"));
    assert_eq!(find(&avatars).as_deref(), Some(b"face".as_slice()));
    let expected = format!("GET /avatar/{}?s=128&d=404 HTTP/1.1", key());
    assert_eq!(requests.recv(), Ok(expected));
    assert_eq!(find(&avatars).as_deref(), Some(b"face".as_slice()));
    assert!(requests.try_recv().is_err());
}

#[test]
fn a_person_without_a_picture_is_remembered() {
    let cache = Fixture::empty_directory();
    let (server, requests) = serve(vec![
        answer("404 Not Found", "nobody"),
        answer("200 OK", "new"),
    ]);
    let avatars = Avatars::new(server, cache.join("avatars"));
    assert_eq!(find(&avatars), None);
    assert_eq!(find(&avatars), None);
    assert_eq!(requests.try_iter().count(), 1);
}

#[test]
fn a_copy_is_good_for_a_week() {
    let cache = Fixture::empty_directory();
    let file = cache.join(key().to_string());
    fs::write(&file, "copy").expect("write a copy");
    grow_old(&file, Duration::from_hours(7 * 24 - 1));
    let (server, requests) = serve(vec![answer("200 OK", "new")]);
    let avatars = Avatars::new(server, cache.path().to_owned());
    assert_eq!(find(&avatars).as_deref(), Some(b"copy".as_slice()));
    assert!(requests.try_recv().is_err());
}

#[test]
fn an_old_copy_is_replaced_if_the_server_answers() {
    let cache = Fixture::empty_directory();
    let file = cache.join(key().to_string());
    fs::write(&file, "old").expect("write a copy");
    grow_old(&file, Duration::from_hours(7 * 24 + 1));
    let answers = vec![answer("500 Oops", ""), answer("200 OK", "new")];
    let (server, _requests) = serve(answers);
    let avatars = Avatars::new(server, cache.path().to_owned());
    assert_eq!(find(&avatars).as_deref(), Some(b"old".as_slice()));
    assert_eq!(find(&avatars).as_deref(), Some(b"new".as_slice()));
    assert_eq!(fs::read(&file).expect("read the copy"), b"new");
}

#[test]
fn what_is_no_answer_is_an_error_and_not_kept() {
    let cache = Fixture::empty_directory();
    let elsewhere = "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n";
    let large = "x".repeat((1 << 20) + 1);
    let answers = vec![elsewhere.to_owned(), answer("200 OK", &large)];
    let (server, _requests) = serve(answers);
    let avatars = Avatars::new(server, cache.path().to_owned());
    let redirected = avatars.find(&key()).expect_err("refuse to go elsewhere");
    assert!(
        matches!(redirected, FetchError::Status(302)),
        "{redirected}",
    );
    let too_large = avatars.find(&key()).expect_err("refuse so many bytes");
    assert!(
        matches!(too_large, FetchError::Connection(_)),
        "{too_large}",
    );
    let kept = fs::read_dir(cache.path()).expect("list the copies");
    assert_eq!(kept.count(), 0);
}

#[test]
fn a_picture_that_cannot_be_kept_is_shown_all_the_same() {
    let cache = Fixture::empty_directory();
    cache.write("file", "");
    let (server, _requests) = serve(vec![answer("200 OK", "face")]);
    let avatars = Avatars::new(server, cache.join("file/below"));
    let found = avatars.find(&key()).expect("find a picture");
    assert_eq!(found.picture.as_deref(), Some(b"face".as_slice()));
    assert!(found.problem.is_some());
}
