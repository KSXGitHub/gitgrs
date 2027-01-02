use super::{Line, Settings, parse_line};
use crate::Environment;
use pretty_assertions::assert_eq;
use std::fs;
use tempfile::TempDir;

fn line(keyword: &str, arguments: &[&str]) -> Option<Line> {
    Some(Line {
        keyword: keyword.to_owned(),
        arguments: arguments.iter().copied().map(str::to_owned).collect(),
    })
}

#[test]
fn a_line_is_a_keyword_and_its_arguments() {
    let cases = [
        ("Port 22", line("port", &["22"])),
        ("  Port=22  ", line("port", &["22"])),
        ("Port = 22", line("port", &["22"])),
        ("\tHost a  b\t!c", line("host", &["a", "b", "!c"])),
        (
            r#"IdentityFile "a key" b"#,
            line("identityfile", &["a key", "b"]),
        ),
        (r#"User """#, line("user", &[""])),
        ("User a=b", line("user", &["a=b"])),
        ("User someone # a comment", line("user", &["someone"])),
        ("User a#b", line("user", &["a#b"])),
        ("User 'single q'", line("user", &["single q"])),
        (r"User back\ slash", line("user", &["back slash"])),
        (
            r#"User mid"dle q"uote'd x'"#,
            line("user", &["middle quoted x"]),
        ),
        (r#"User a\b\\c\"d\'e"#, line("user", &[r#"a\b\c"d'e"#])),
        (
            r#"User "in\ double\"q""#,
            line("user", &[r#"in\ double"q"#]),
        ),
        (r#"User "it's""#, line("user", &["it's"])),
    ];
    for (text, expected) in cases {
        assert_eq!(parse_line(text), expected, "{text}");
    }
}

#[test]
fn a_line_without_a_keyword_or_an_argument_says_nothing() {
    for text in [
        "",
        "  ",
        "# Port 22",
        "Port",
        "Port #",
        "= 22",
        r#"User "someone"#,
        "User some'one",
    ] {
        assert_eq!(parse_line(text), None, "{text}");
    }
}

/// A home directory with the files of a configuration.
fn home(files: &[(&str, &str)]) -> TempDir {
    let home = TempDir::new().expect("a temporary directory");
    fs::create_dir(home.path().join(".ssh")).expect("make a directory");
    for (name, content) in files {
        fs::write(home.path().join(".ssh").join(name), content).expect("write a file");
    }
    home
}

fn settings(home: &TempDir, host: &str, user: Option<&str>) -> Settings {
    let environment = [("HOME", home.path())].into_iter().collect::<Environment>();
    Settings::of_host(&environment, host, user)
}

#[test]
fn the_first_value_that_applies_to_the_host_counts() {
    let home = home(&[(
        "config",
        "Compression yes\n\
         Host *.example.com !old.example.com\n  User inner\n  Port 1\n\
         Host *\n  User outer\n  Port 2\n",
    )]);
    let inner = settings(&home, "git.example.com", None);
    assert_eq!(inner.first("user"), Some("inner"));
    assert_eq!(inner.all("port").count(), 2);
    assert!(inner.is_on("compression"));
    let outer = settings(&home, "old.example.com", None);
    assert_eq!(outer.first("user"), Some("outer"));
    assert!(outer.is_on("compression"));
    assert!(!outer.is_on("port"));
}

#[test]
fn a_match_line_needs_every_criterion() {
    let home = home(&[(
        "config",
        "Host alias\n  HostName real.example.com\n\
         Match host *.example.com user git\n  Port 1\n\
         Match originalhost alias !user git\n  Port 2\n\
         Match exec true\n  Port 3\n\
         Match host other,third\n  Port 4\n\
         Match user\n  Port 5\n\
         Match all\n  Port 6\n",
    )]);
    let port = |host, user| settings(&home, host, user).first("port").map(str::to_owned);
    assert_eq!(port("alias", Some("git")).as_deref(), Some("1"));
    assert_eq!(port("alias", Some("someone")).as_deref(), Some("2"));
    assert_eq!(port("third", None).as_deref(), Some("4"));
    assert_eq!(port("alias", None).as_deref(), Some("6"));
}

#[test]
fn an_included_file_applies_where_it_is_included() {
    let home = home(&[
        (
            "config",
            "Host a\n  Include conf?/*.conf missing\n  Port 1\nHost b\n  Port 2\n",
        ),
        ("loop", "Include loop\nUser everyone\n"),
    ]);
    for (directory, file, content) in [
        ("conf1", "1.conf", "User first\nHost b\n  Compression yes\n"),
        ("conf1", "2.conf", "User second\n"),
        ("conf1", "3.other", "User third\n"),
        ("conf1", ".4.conf", "User fourth\n"),
    ] {
        let directory = home.path().join(".ssh").join(directory);
        fs::create_dir_all(&directory).expect("make a directory");
        fs::write(directory.join(file), content).expect("write a file");
    }
    let first = settings(&home, "a", None);
    let users = first.all("user").flatten().collect::<Vec<_>>();
    assert_eq!(users, ["first", "second"]);
    assert_eq!(first.first("port"), Some("1"));
    let second = settings(&home, "b", None);
    assert_eq!(second.first("user"), None);
    assert_eq!(second.first("compression"), None);
    assert_eq!(second.first("port"), Some("2"));

    let config = home.path().join(".ssh/config");
    fs::write(config, "Include ~/.ssh/loop\n").expect("write a file");
    assert_eq!(settings(&home, "a", None).first("user"), Some("everyone"));
}
