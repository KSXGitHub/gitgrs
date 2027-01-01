use super::{served, try_fetch};
use crate::support::{HttpServer, Options, Refusal, follower, session};
use gitgrs_remote::RemoteError;
use pretty_assertions::assert_eq;
use std::net::TcpListener;

/// What a fetch fails with where every answer is the same.
fn error_after(status: &'static str, content_type: &'static str, body: &'static str) -> String {
    let directory = served();
    let options = Options {
        refusal: Some(Refusal {
            status,
            content_type,
            body,
        }),
        ..Options::default()
    };
    let server = HttpServer::with_options(directory.path(), options);
    let url = server.url("source.git");
    let error = try_fetch(&follower(&url), &session()).expect_err("refused");
    error.to_string().replace(&url, "URL")
}

#[test]
fn the_user_sees_what_the_server_explains_in_plain_text() {
    let text = "text/plain; charset=utf-8";
    assert_eq!(
        error_after("500 Internal Server Error", text, "the disk is full\n"),
        "the server reported: the disk is full",
    );
    assert_eq!(
        error_after("403 Forbidden", "text/plain", "pay first"),
        "the server reported: pay first",
    );
}

#[test]
fn a_server_that_explains_nothing_is_described_by_its_status() {
    let page = "<h1>Sorry</h1>";
    for (status, content_type, body, expected) in [
        (
            "500 Oops",
            "text/html",
            page,
            "URL answered with the HTTP status 500",
        ),
        (
            "500 Oops",
            "text/plain",
            " \n",
            "URL answered with the HTTP status 500",
        ),
        (
            "403 Forbidden",
            "text/html",
            page,
            "URL does not allow this account to access the repository",
        ),
        (
            "410 Gone",
            "text/plain",
            "gone",
            "there is no repository at URL",
        ),
    ] {
        assert_eq!(error_after(status, content_type, body), expected);
    }
}

#[test]
fn a_web_page_is_no_repository() {
    assert_eq!(
        error_after("200 OK", "text/html; charset=utf-8", "<h1>Welcome</h1>"),
        "there is no repository at URL",
    );
}

#[test]
fn a_server_that_redirects_for_ever_is_an_error() {
    let directory = served();
    let options = Options {
        new_address: "/moved".to_owned(),
        ..Options::default()
    };
    let server = HttpServer::with_options(directory.path(), options);
    let error = try_fetch(&follower(&server.url("moved/source.git")), &session());
    assert!(
        matches!(
            error,
            Err(RemoteError::Redirect {
                reason: "there are too many redirects",
                ..
            }),
        ),
        "{error:?}",
    );
}

#[test]
fn a_repository_that_is_not_there_is_named() {
    let directory = served();
    let server = HttpServer::start(directory.path());
    let url = server.url("other.git");
    assert!(matches!(
        try_fetch(&follower(&url), &session()),
        Err(RemoteError::RepositoryNotFound { url: named }) if named == url,
    ));
}

#[test]
fn a_port_without_a_server_refuses_the_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind to a free port");
    let address = listener.local_addr().expect("the address").to_string();
    drop(listener);
    assert!(matches!(
        try_fetch(&follower(&format!("http://{address}/source.git")), &session()),
        Err(RemoteError::ConnectionRefused { address: named }) if named == address,
    ));
}
