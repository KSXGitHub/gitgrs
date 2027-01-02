use super::{HostedRepository, hosted_repository};
use crate::Environment;
use gitgrs_fixture::Fixture;
use gitgrs_git::{RemoteName, Repository};
use pretty_assertions::assert_eq;

/// A user with an `ssh_config` file, and a repository whose remote has this URL.
fn hosted(url: &str) -> Option<HostedRepository> {
    let home = Fixture::empty_directory();
    home.write(
        ".ssh/config",
        "Host work\n  HostName git.example.com\n  Port 2222\n",
    );
    let environment: Environment = [("HOME", home.path())].into_iter().collect();
    let fixture = Fixture::new();
    fixture.git(["config", "url.https://example.org/.insteadOf", "short:"]);
    fixture.git(["remote", "add", "origin", url]);
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let remote = RemoteName::new("origin").expect("name a remote");
    hosted_repository(&repository, &remote, &environment).expect("read the URL")
}

#[test]
fn every_way_to_write_a_url_leads_to_a_website() {
    for (url, is_encrypted, host, port, path) in [
        (
            "https://example.org/a/b.git",
            true,
            "example.org",
            None,
            "/a/b.git",
        ),
        (
            "https://me:word@example.org:8443/a/b",
            true,
            "example.org",
            Some(8443),
            "/a/b",
        ),
        (
            "http://example.org:3000/a/b%20c",
            false,
            "example.org",
            Some(3000),
            "/a/b c",
        ),
        (
            "git@example.org:a/b.git",
            true,
            "example.org",
            None,
            "a/b.git",
        ),
        (
            "ssh://git@example.org:2222/a/b",
            true,
            "example.org",
            None,
            "/a/b",
        ),
        ("git://example.org/a/b", true, "example.org", None, "/a/b"),
        ("work:a/b", true, "git.example.com", None, "a/b"),
        ("short:a/b", true, "example.org", None, "/a/b"),
    ] {
        let expected = HostedRepository {
            is_encrypted,
            host: host.to_owned(),
            port,
            path: path.to_owned(),
        };
        assert_eq!(hosted(url), Some(expected), "{url}");
    }
}

#[test]
fn a_repository_on_this_machine_is_on_no_server() {
    for url in ["/srv/a", "../a", "file:///srv/a"] {
        assert_eq!(hosted(url), None, "{url}");
    }
}
