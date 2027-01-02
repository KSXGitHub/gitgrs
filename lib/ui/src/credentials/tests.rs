use super::{Asker, Questions};
use crate::{
    Start,
    operation::{self, Outcome},
    testing::Stage,
};
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    HostDecision, HostKeyRequest, PassphraseRequest, PasswordRefusal, PasswordRequest, Prompt,
    RemoteUrl, Secret,
};
use gitgrs_worker::Waker;
use pretty_assertions::assert_eq;
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc::channel,
    thread::{self, Scope, ScopedJoinHandle},
    time::Duration,
};

/// What `ada` with the password `secret` sends.
const AUTHORIZED: &str = "Authorization: Basic YWRhOnNlY3JldA==";

/// Answer one request. Returns whether it had the right password.
fn answer(mut connection: TcpStream) -> bool {
    let reader = BufReader::new(connection.try_clone().expect("clone the connection"));
    let head = reader.lines().map_while(Result::ok);
    let head: Vec<_> = head.take_while(|line| !line.is_empty()).collect();
    let mut lines = head.iter();
    let is_authorized = lines.any(|line| line.eq_ignore_ascii_case(AUTHORIZED));
    let status = if is_authorized {
        "404 Not Found"
    } else {
        "401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"Test\""
    };
    let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    connection.write_all(answer.as_bytes()).expect("answer");
    is_authorized
}

#[test]
fn a_server_gets_the_password_that_was_entered() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("listen");
    let address = listener.local_addr().expect("have an address");
    let fixture = Fixture::new();
    fixture.commit_file("one.txt", "one\n", "Begin");
    let url = format!("http://{address}/project.git");
    fixture.git(["remote", "add", "origin", &url]);
    // Nobody waits for this thread, so that a failure ends the test.
    let server = thread::Builder::new().spawn(move || {
        let connections = listener.incoming().map_while(Result::ok);
        connections.map(answer).find(|is_authorized| *is_authorized)
    });
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Begin");
    stage.secondary_click("Remotes");
    stage.wait_for("Fetch all remotes");
    stage.click("Fetch all remotes");
    stage.wait_for("Password required for");
    stage.write("ada");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.write("wrong");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("That was not accepted.");
    stage.picture("password");
    stage.write("secret");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("There is no repository at");
    let server = server.expect("start the server").join();
    assert_eq!(server.expect("serve"), Some(true));
}

/// Ask something, and have the user of the stage answer it.
fn ask<'scope, Answer: Send + 'scope>(
    scope: &'scope Scope<'scope, '_>,
    stage: &mut Stage,
    question: impl FnOnce(&Asker) -> Answer + Send + 'scope,
) -> ScopedJoinHandle<'scope, Answer> {
    let (sender, receiver) = channel();
    stage.listen_to(Questions(receiver));
    let asker = Asker {
        questions: sender,
        waker: Waker::new(|| {}),
    };
    scope.spawn(move || question(&asker))
}

fn host() -> HostKeyRequest {
    HostKeyRequest {
        host: "example.com".to_owned(),
        port: 22,
        algorithm: "ssh-ed25519".to_owned(),
        fingerprint: "SHA256:abc".to_owned(),
        has_other_key: true,
    }
}

#[test]
fn the_user_decides_about_an_unknown_server() {
    let choices = [
        ("Connect once", HostDecision::TrustOnce),
        ("Trust and remember", HostDecision::TrustAlways),
        ("Cancel", HostDecision::Refuse),
    ];
    for (button, expected) in choices {
        let mut stage = Stage::start(crate::Start::default());
        thread::scope(|scope| {
            let decision = ask(scope, &mut stage, |asker| asker.trust_host(&host()));
            stage.wait_for("SHA256:abc");
            stage.picture("host-key");
            let is_named = stage.shows("“example.com” is not known yet");
            assert!(stage.shows("This server had a key of another kind so far."));
            stage.click(button);
            assert_eq!(decision.join().expect("answer"), expected);
            assert!(is_named);
        });
    }
}

#[test]
fn a_closed_question_has_no_answer() {
    let request = PassphraseRequest {
        key_file: "/keys/mine".into(),
        refused: false,
    };
    for (key, expected) in [(Key::Escape, None), (Key::Enter, Some("abc"))] {
        let mut stage = Stage::start(crate::Start::default());
        thread::scope(|scope| {
            let secret = ask(scope, &mut stage, |asker| asker.passphrase(&request));
            stage.wait_for("Passphrase required for /keys/mine");
            stage.write("abc");
            stage.key(Modifiers::NONE, key);
            let secret = secret.join().expect("answer");
            assert_eq!(secret.as_ref().map(Secret::expose), expected);
        });
    }
}

/// A text that was undone must not go to another server.
#[test]
fn a_secret_is_forgotten_with_its_dialog() {
    let request = |name: &str| PassphraseRequest {
        key_file: format!("/keys/{name}").into(),
        refused: false,
    };
    let mut stage = Stage::start(crate::Start::default());
    thread::scope(|scope| {
        for (name, key) in [("first", Key::A), ("second", Key::Z)] {
            let request = request(name);
            let secret = ask(scope, &mut stage, move |asker| asker.passphrase(&request));
            stage.wait_for(&format!("/keys/{name}"));
            if name == "first" {
                stage.write("abc");
                // Only what has been there for a second can come back.
                thread::sleep(Duration::from_millis(1100));
                stage.frame();
            }
            stage.key(Modifiers::COMMAND, key);
            stage.key(Modifiers::NONE, Key::Enter);
            let secret = secret.join().expect("answer");
            let expected = if name == "first" { "abc" } else { "" };
            assert_eq!(secret.as_ref().map(Secret::expose), Some(expected));
        }
    });
}

#[test]
fn the_user_decides_whether_a_password_is_remembered() {
    let until_the_end = "Remember until gitgrs ends";
    let with_helper = "Remember, and give to the credential helper of git";
    for (question, box_label, is_unchecked, is_remembered) in [
        (None, until_the_end, false, true),
        (None, until_the_end, true, false),
        (None, with_helper, true, false),
        (Some("Code from your phone:"), until_the_end, false, false),
    ] {
        let request = PasswordRequest {
            url: RemoteUrl::parse("https://example.com/project.git").unwrap(),
            user: Some("ada".to_owned()),
            question: question.map(str::to_owned),
            refusal: None,
            has_helper: box_label == with_helper,
        };
        let mut stage = Stage::start(Start::default());
        thread::scope(|scope| {
            let answer = ask(scope, &mut stage, |asker| asker.user_password(&request));
            stage.wait_for("Password required for https://example.com/project.git");
            assert_eq!(stage.shows(box_label), question.is_none());
            stage.write("secret");
            if is_unchecked {
                stage.click(box_label);
            }
            stage.click("Continue");
            let answer = answer.join().expect("answer").expect("a password");
            assert_eq!(answer.credential.user, "ada");
            assert_eq!(answer.credential.password.expose(), "secret");
            assert_eq!(answer.is_remembered, is_remembered);
        });
    }
}

#[test]
fn a_question_says_what_was_wrong_with_the_password_before() {
    let wrong = "That was not accepted.";
    let not_allowed = "The server does not allow that with this user and password.";
    for (refusal, expected) in [
        (None, [false, false]),
        (Some(PasswordRefusal::Wrong), [true, false]),
        (Some(PasswordRefusal::NotAllowed), [false, true]),
    ] {
        let request = PasswordRequest {
            url: RemoteUrl::parse("https://example.com/project.git").unwrap(),
            user: Some("ada".to_owned()),
            question: None,
            refusal,
            has_helper: false,
        };
        let mut stage = Stage::start(Start::default());
        thread::scope(|scope| {
            let answer = ask(scope, &mut stage, |asker| asker.user_password(&request));
            stage.wait_for("Password required for");
            let shown = [wrong, not_allowed].map(|text| stage.shows(text));
            if refusal == Some(PasswordRefusal::NotAllowed) {
                stage.settled_picture("password-not-allowed");
            }
            stage.key(Modifiers::NONE, Key::Escape);
            assert!(answer.join().expect("answer").is_none());
            assert_eq!(shown, expected);
        });
    }
}

/// One question is shown, and the other has only been asked.
#[test]
fn a_window_closes_although_its_questions_have_no_answer() {
    let mut stage = Stage::start(Start::default());
    let (sender, receiver) = channel();
    stage.listen_to(Questions(receiver));
    let (report, decisions) = channel();
    let (begin, begun) = channel();
    let ask = |stage: &mut Stage| {
        let asker = Asker {
            questions: sender.clone(),
            waker: Waker::new(|| {}),
        };
        let (report, begin) = (report.clone(), begin.clone());
        stage.act(|env| {
            operation::start("Fetching", env, move |_, _| {
                begin.send(()).expect("the test listens");
                report
                    .send(asker.trust_host(&host()))
                    .expect("the test listens");
                Ok(Outcome::default())
            });
        });
    };
    ask(&mut stage);
    stage.wait_for("SHA256:abc");
    ask(&mut stage);
    for _ in 0..2 {
        begun.recv().expect("the job begins");
    }
    stage.close();
    assert_eq!(decisions.try_recv(), Ok(HostDecision::Refuse));
    assert_eq!(decisions.try_recv(), Ok(HostDecision::Refuse));
}
