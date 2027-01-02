use super::{RemoteUrl, target_directory_name};
use crate::{Environment, RemoteError};
use bstr::ByteSlice;
use pretty_assertions::assert_eq;
use std::path::PathBuf;

fn url(text: &str) -> RemoteUrl {
    RemoteUrl::parse(text).expect("a valid URL")
}

#[test]
fn a_url_is_shown_without_what_could_be_a_secret() {
    let cases = [
        ("https://user:secret@host/path", "https://host/path"),
        ("https://token@host:8443/path", "https://host:8443/path"),
        ("ssh://git:secret@host/path", "ssh://git@host/path"),
        ("git@host:path", "git@host:path"),
        ("/a/path", "/a/path"),
    ];
    for (text, shown) in cases {
        assert_eq!(url(text).to_string(), shown);
        assert_eq!(format!("{:?}", url(text)), format!("RemoteUrl({shown})"));
    }
}

#[test]
fn an_error_about_a_url_does_not_show_a_secret_either() {
    let cases = [
        ("https://user:secret@host:port/", "https://host:port/"),
        ("https://host:port/@", "https://host:port/@"),
        ("", ""),
    ];
    for (text, shown) in cases {
        let error = RemoteUrl::parse(text).expect_err("not a URL");
        let RemoteError::InvalidUrl { url, .. } = &error else {
            panic!("{error:?}");
        };
        assert_eq!(url, shown);
        assert!(!error.to_string().contains("secret"), "{error}");
    }
}

#[test]
fn a_user_name_is_kept_in_the_configuration_and_a_password_is_not() {
    let stored = url("https://user:secret@host/path").without_password();
    assert_eq!(stored, "https://user@host/path");
}

#[test]
fn a_relative_url_starts_at_the_one_that_refers_to_it() {
    let cases = [
        ("https://host/a/b.git", "../c.git", "https://host/a/c.git"),
        ("https://host/a/b/", "../../c", "https://host/c"),
        ("https://host/a/b", "./c", "https://host/a/b/c"),
        ("https://host/a", "https://other/c", "https://other/c"),
        ("git@host:a/b.git", "../c.git", "git@host:a/c.git"),
        ("/repositories/a", "../b", "/repositories/b"),
    ];
    for (base, relative, joined) in cases {
        let found = url(base).join(relative.as_bytes().as_bstr());
        assert_eq!(
            found.expect("a valid URL"),
            url(joined),
            "{base} {relative}",
        );
    }
}

#[test]
fn a_url_that_is_written_down_leads_to_the_same_path() {
    for (text, path) in [
        ("ssh://host/~/a%20b", "~/a b"),
        ("ssh://host/~me/%E1%BA%BF", "~me/ế"),
        ("ssh://host:22/~/a%2520b", "~/a%20b"),
        ("git://host/~/a%3Fb", "~/a?b"),
        ("ssh://host/a%20b", "/a b"),
        ("git@host:~/a%20b", "~/a%20b"),
    ] {
        assert_eq!(url(text).inner().path, path, "{text}");
        let written = url(text).without_password();
        assert_eq!(url(&written.to_string()).inner().path, path, "{text}");
    }
}

#[test]
fn only_a_url_has_escapes_in_the_path_of_a_repository_on_this_machine() {
    for (text, path) in [
        ("file:///a%20b/%E1%BA%BF", "/a b/ế"),
        ("file:///a%2520b", "/a%20b"),
        ("file:///100%", "/100%"),
        ("file:///a+b", "/a+b"),
        ("/a%20b", "/a%20b"),
    ] {
        assert_eq!(url(text).local_path(), PathBuf::from(path), "{text}");
    }
}

#[test]
fn a_password_belongs_to_a_scheme_a_host_and_a_port() {
    assert_eq!(url("https://a@host/x").origin(), "https://host:443");
    assert_eq!(url("https://host:443/y").origin(), "https://host:443");
    assert_eq!(url("http://host/x").origin(), "http://host:80");
}

#[test]
fn a_relative_path_becomes_absolute() {
    let here = std::env::current_dir().expect("a current directory");
    let environment = Environment::from_iter([("HOME", "/home/me")]);
    let absolute = |text| url(text).absolute(&environment).expect("a valid path");
    for (relative, expected) in [
        ("some/dir", here.join("some/dir")),
        ("~/some/dir", PathBuf::from("/home/me/some/dir")),
        ("~some/dir", here.join("~some/dir")),
        ("/some/~/dir", PathBuf::from("/some/~/dir")),
    ] {
        let path = expected.to_str().expect("a plain path");
        assert_eq!(absolute(relative).inner().path, path);
    }
    let elsewhere = "https://host/some/dir";
    assert_eq!(absolute(elsewhere), url(elsewhere));
}

#[test]
fn the_name_of_a_directory_comes_from_the_last_part() {
    let cases = [
        ("https://host/a/b.git", Some("b")),
        ("https://host/a/b.git/", Some("b")),
        ("https://host/a/b", Some("b")),
        ("git@host:b.git", Some("b")),
        ("  /a/b//  ", Some("b")),
        ("/a/.git", Some("a")),
        ("https://h.example:8080/", Some("h.example")),
        ("ssh://git@h.example:22/", Some("h.example")),
        ("https://u@h.example", Some("h.example")),
        ("https://u:p@h.example:80", Some("h.example")),
        ("git@h.example:", Some("h.example")),
        ("host:22", Some("host")),
        ("host:a:b", Some("b")),
        ("ssh://h:22/a:33", Some("33")),
        ("/a/b:22/", Some("22")),
        ("https://h.example/a@b", Some("a@b")),
        ("https://h.example:8080/x.git", Some("x")),
        ("https://h.example/.git", Some("h.example")),
        ("", None),
        ("/", None),
        ("https://", None),
        ("..", None),
    ];
    for (url, name) in cases {
        assert_eq!(target_directory_name(url, false).as_deref(), name, "{url}");
    }
    assert_eq!(
        target_directory_name("https://host/b", true).as_deref(),
        Some("b.git"),
    );
}
