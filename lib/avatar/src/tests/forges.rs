use super::{answer, grow_old, serve};
use crate::{AvatarKey, Avatars, FetchError, servers::Servers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{fs, sync::mpsc::Receiver, time::Duration};

const GITHUB: &str = "35870713+ada@users.noreply.github.com";
const GITLAB: &str = "116-ada@users.noreply.gitlab.com";
const CODEBERG: &str = "ada@noreply.codeberg.org";
/// Nobody listens there, so that a question to it is an error.
const NOWHERE: &str = "http://127.0.0.1:1";

fn nowhere() -> Servers {
    Servers::all_at(NOWHERE.to_owned())
}

fn key(email: &str) -> AvatarKey {
    AvatarKey::of(email).expect("name a picture")
}

fn find(avatars: &Avatars, email: &str) -> Option<Vec<u8>> {
    let found = avatars.find(&key(email)).expect("find a picture");
    assert!(found.problem.is_none(), "{:?}", found.problem);
    found.picture
}

/// What was asked for, without the method and the version.
fn paths(requests: &Receiver<String>) -> Vec<String> {
    let path = |request: String| request.split(' ').nth(1).map(str::to_owned);
    requests.try_iter().filter_map(path).collect()
}

fn redirect(place: &str) -> String {
    format!(
        "HTTP/1.1 303 See Other\r\nLocation: {place}\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n",
    )
}

fn users(avatar_url: &str) -> String {
    let body = format!(r#"[{{"id":116,"username":"ada","avatar_url":"{avatar_url}"}}]"#);
    answer("200 OK", &body)
}

#[test]
fn github_is_asked_by_number_or_else_by_name() {
    let cache = Fixture::empty_directory();
    let (github, requests) = serve(vec![answer("200 OK", "face"); 3]);
    let servers = Servers {
        github,
        ..nowhere()
    };
    let avatars = Avatars::with(servers, cache.path().to_owned());
    let emails = [
        GITHUB,
        "ada@users.noreply.github.com",
        "robo[bot]@users.noreply.github.com",
    ];
    for email in emails {
        assert_eq!(find(&avatars, email).as_deref(), Some(b"face".as_slice()));
        assert_eq!(find(&avatars, email).as_deref(), Some(b"face".as_slice()));
    }
    let expected = ["/u/35870713?s=128", "/ada?s=128", "/robo%5Bbot%5D?s=128"];
    assert_eq!(paths(&requests), expected);
}

#[test]
fn gitlab_says_where_its_picture_is() {
    let cache = Fixture::empty_directory();
    let (gitlab, requests) = serve(vec![
        users("/uploads/-/system/user/avatar/116/a.png?v=1798859206"),
        answer("200 OK", "face"),
    ]);
    let servers = Servers {
        gitlab,
        ..nowhere()
    };
    let avatars = Avatars::with(servers, cache.path().to_owned());
    assert_eq!(find(&avatars, GITLAB).as_deref(), Some(b"face".as_slice()));
    let expected = [
        "/api/v4/users?username=ada",
        "/uploads/-/system/user/avatar/116/a.png?width=128",
    ];
    assert_eq!(paths(&requests), expected);
}

#[test]
fn gitlab_may_refer_to_gravatar() {
    let cache = Fixture::empty_directory();
    let url = r"https://secure.gravatar.com/avatar/0bc8?s=80\u0026d=identicon";
    let (gitlab, _requests) = serve(vec![users(url)]);
    let (gravatar, requests) = serve(vec![answer("200 OK", "face")]);
    let servers = Servers {
        gitlab,
        gravatar,
        ..nowhere()
    };
    let avatars = Avatars::with(servers, cache.path().to_owned());
    assert_eq!(find(&avatars, GITLAB).as_deref(), Some(b"face".as_slice()));
    assert_eq!(paths(&requests), ["/avatar/0bc8?s=128&d=404"]);
}

#[test]
fn gitlab_shows_nobody_else_and_leads_nowhere_else() {
    let (elsewhere, requests) = serve(vec![answer("200 OK", "trap")]);
    let other = r#"[{"id":117,"avatar_url":"/uploads/a.png"}]"#;
    let answers = [
        users(&format!("{elsewhere}/uploads/a.png")),
        answer("200 OK", other),
        answer("200 OK", "[]"),
        answer("200 OK", r#"[{"id":116,"avatar_url":null}]"#),
    ];
    for answer in answers {
        let cache = Fixture::empty_directory();
        let (gitlab, asked) = serve(vec![answer]);
        let servers = Servers {
            gitlab,
            ..nowhere()
        };
        let avatars = Avatars::with(servers, cache.path().to_owned());
        assert_eq!(find(&avatars, GITLAB), None);
        assert_eq!(find(&avatars, GITLAB), None);
        assert_eq!(asked.try_iter().count(), 1);
    }
    assert!(requests.try_recv().is_err());
}

#[test]
fn an_answer_of_gitlab_that_cannot_be_read_is_an_error() {
    let answers = [
        "<html>",
        r#"{"id":116}"#,
        r#"[{"id":"116"}]"#,
        r#"[{"avatar_url":"/uploads/a.png"}]"#,
    ];
    for text in answers {
        let cache = Fixture::empty_directory();
        let (server, _requests) = serve(vec![answer("200 OK", text)]);
        let avatars = Avatars::new(server, cache.path().to_owned());
        let error = avatars.find(&key(GITLAB)).expect_err("read no user");
        assert!(matches!(error, FetchError::Unreadable), "{text}: {error}");
    }
}

#[test]
fn codeberg_refers_to_its_own_picture() {
    let cache = Fixture::empty_directory();
    let (codeberg, requests) = serve(vec![
        redirect("/avatars/0bc8?size=512"),
        answer("200 OK", "face"),
    ]);
    let servers = Servers {
        codeberg,
        ..nowhere()
    };
    let avatars = Avatars::with(servers, cache.path().to_owned());
    assert_eq!(
        find(&avatars, CODEBERG).as_deref(),
        Some(b"face".as_slice()),
    );
    let expected = ["/user/avatar/ada/128", "/avatars/0bc8?size=128"];
    assert_eq!(paths(&requests), expected);
}

#[test]
fn codeberg_leads_nowhere_else() {
    let (elsewhere, requests) = serve(vec![answer("200 OK", "trap")]);
    let places = [
        format!("{elsewhere}/avatars/0bc8"),
        format!("{}/avatars/0bc8", elsewhere.replace("http:", "")),
        "/assets/img/avatar_default.png".to_owned(),
    ];
    for place in places {
        let cache = Fixture::empty_directory();
        let (codeberg, asked) = serve(vec![redirect(&place), answer("200 OK", "trap")]);
        let servers = Servers {
            codeberg,
            ..nowhere()
        };
        let avatars = Avatars::with(servers, cache.path().to_owned());
        assert_eq!(find(&avatars, CODEBERG), None, "{place}");
        assert_eq!(asked.try_iter().count(), 1);
    }
    assert!(requests.try_recv().is_err());
}

/// The next one would be turned down as well, and more questions make it last longer.
#[test]
fn a_server_that_turns_a_question_down_is_left_alone() {
    for status in ["403 Forbidden", "429 Too Many Requests"] {
        let cache = Fixture::empty_directory();
        let old = cache.join("github-number-2");
        fs::write(&old, "old").expect("write a copy");
        grow_old(&old, Duration::from_hours(7 * 24 + 1));
        let (github, requests) = serve(vec![answer(status, ""), answer("200 OK", "face")]);
        let (codeberg, _requests) = serve(vec![answer("200 OK", "face")]);
        let servers = Servers {
            github,
            codeberg,
            ..nowhere()
        };
        let avatars = Avatars::with(servers, cache.path().to_owned());
        let refused = avatars.find(&key(GITHUB)).expect_err("find no picture");
        assert!(matches!(refused, FetchError::Status(_)), "{refused}");
        let avatars = avatars.clone();
        let other = avatars.find(&key("1+bob@users.noreply.github.com"));
        let other = other.expect_err("do not ask");
        assert!(matches!(other, FetchError::Resting), "{other}");
        let copy = find(&avatars, "2+eve@users.noreply.github.com");
        assert_eq!(copy.as_deref(), Some(b"old".as_slice()));
        assert_eq!(requests.try_iter().count(), 1);
        assert!(find(&avatars, CODEBERG).is_some());
    }
}
