use super::{Target, UnknownHost};
use crate::{Environment, RemoteUrl, socket::Address};
use pretty_assertions::assert_eq;
use ring::digest::{SHA1_FOR_LEGACY_USE_ONLY, digest};
use rustix::process::getuid;
use std::{fs, path::PathBuf};
use tempfile::TempDir;

/// The user `local` with an `ssh_config` file.
struct User {
    home: TempDir,
    environment: Environment,
}

impl User {
    fn new(config: &str) -> Self {
        let home = TempDir::new().expect("a temporary directory");
        fs::create_dir(home.path().join(".ssh")).expect("make a directory");
        fs::write(home.path().join(".ssh/config"), config).expect("write a file");
        let path = home.path().display().to_string();
        let variables = [
            ("HOME", path.as_str()),
            ("USER", "local"),
            ("SSH_AUTH_SOCK", "/run/agent"),
            ("SOCKET", "/run/other"),
        ];
        let environment = variables.into_iter().collect();
        Self { home, environment }
    }

    fn target(&self, url: &str) -> Target {
        let url = RemoteUrl::parse(url).expect("a valid URL");
        Target::new(url, &self.environment).expect("a target")
    }

    fn in_home(&self, paths: &[&str]) -> Vec<PathBuf> {
        paths
            .iter()
            .map(|path| self.home.path().join(path))
            .collect()
    }
}

fn address(host: &str, port: u16) -> Address {
    let host = host.to_owned();
    Address { host, port }
}

#[test]
fn the_url_comes_before_the_configuration_and_that_before_the_defaults() {
    let user = User::new("Host alias\n  HostName %h.example.com\n  Port 2222\n  User remote\n");
    let plain = user.target("ssh://host/path");
    assert_eq!(
        (plain.address, plain.user.as_str()),
        (address("host", 22), "local"),
    );
    let configured = user.target("alias:path");
    assert_eq!(configured.address, address("alias.example.com", 2222));
    assert_eq!(configured.user, "remote");
    let explicit = user.target("ssh://git@alias:22/path");
    assert_eq!(explicit.address, address("alias.example.com", 22));
    assert_eq!(explicit.user, "git");
}

#[test]
fn a_server_without_a_user_name_is_an_error() {
    let url = RemoteUrl::parse("ssh://host/path").expect("a valid URL");
    let error = Target::new(url, &Environment::default()).err();
    let error = error.expect("nobody is named").to_string();
    assert!(error.contains("user name"), "{error}");
}

#[test]
fn a_known_host_is_named_by_its_address_or_its_alias() {
    let user = User::new("Host alias\n  HostKeyAlias real\n");
    assert_eq!(user.target("ssh://host/x").known_as(), "host");
    assert_eq!(user.target("ssh://host:2222/x").known_as(), "[host]:2222");
    assert_eq!(user.target("ssh://alias:2222/x").known_as(), "real");
}

#[test]
fn the_identity_files_are_the_configured_ones_or_else_the_usual_ones() {
    let usual = [".ssh/id_ed25519", ".ssh/id_ecdsa", ".ssh/id_rsa"];
    let user = User::new("");
    let target = user.target("ssh://host/x");
    assert_eq!(target.identity_files(), user.in_home(&usual));
    assert!(!target.uses_identity_files_only());
    let user = User::new(
        "IdentityFile ~/%r@%h:%p-%n-%u-100%%\nIdentityFile %d/two\n\
         IdentityFile ${SOCKET}\nIdentityFile ${MISSING}/three\n\
         IdentityFile ~/%q\nIdentityFile none\nIdentitiesOnly yes\n\
         Host alias\n  HostName real\n",
    );
    let target = user.target("ssh://git@alias:1/x");
    let mut expected = user.in_home(&["git@real:1-alias-local-100%", "two"]);
    expected.push(PathBuf::from("/run/other"));
    assert_eq!(target.identity_files(), expected);
    assert!(target.uses_identity_files_only());
    let none = User::new("IdentityFile none\n").target("ssh://host/x");
    assert!(none.identity_files().is_empty());
}

#[test]
fn a_path_can_depend_on_everything_that_ssh_knows_of_a_connection() {
    let path = |url: &str, token: &str| {
        let config = format!(
            "Host alias\n  HostName real\n  HostKeyAlias key\n  ProxyJump a,b\n\
             Host *\n  IdentityFile /%{token}\n",
        );
        let files = User::new(&config).target(url).identity_files();
        files.first().expect("one file").display().to_string()
    };
    let host = fs::read_to_string("/proc/sys/kernel/hostname").expect("the name of the computer");
    let host = host.trim();
    let short = host.split('.').next().expect("a first part");
    let configured = "ssh://git@alias:1/x";
    assert_eq!(path(configured, "i"), format!("/{}", getuid().as_raw()));
    assert_eq!(path(configured, "j"), "/a,b");
    assert_eq!(path(configured, "k"), "/key");
    assert_eq!(path(configured, "l"), format!("/{host}"));
    assert_eq!(path(configured, "L"), format!("/{short}"));
    let plain = "ssh://git@other:1/x";
    assert_eq!(path(plain, "j"), "/");
    assert_eq!(path(plain, "k"), "/other");
    for (url, rest) in [(configured, "real1gita,b"), (plain, "other1git")] {
        let hash = digest(
            &SHA1_FOR_LEGACY_USE_ONLY,
            format!("{host}{rest}").as_bytes(),
        );
        let hash = format!("{hash:?}").replace("SHA1:", "");
        assert_eq!(path(url, "C"), format!("/{hash}"));
    }
}

#[test]
fn the_agent_is_that_of_the_environment_unless_the_configuration_names_one() {
    let agent = |setting: &str| User::new(setting).target("ssh://host/x").agent();
    for (setting, expected) in [
        ("", Some("/run/agent")),
        ("IdentityAgent SSH_AUTH_SOCK", Some("/run/agent")),
        ("IdentityAgent /a/socket", Some("/a/socket")),
        ("IdentityAgent $SOCKET", Some("/run/other")),
        ("IdentityAgent ${SOCKET}.%h", Some("/run/other.host")),
        ("IdentityAgent $MISSING", None),
        ("IdentityAgent none", None),
    ] {
        assert_eq!(agent(setting), expected.map(PathBuf::from), "{setting}");
    }
}

#[test]
fn the_known_hosts_files_of_the_user_come_first() {
    let user = User::new("");
    let files = user.target("ssh://host/x").known_hosts_files();
    let expected = user.in_home(&[".ssh/known_hosts", ".ssh/known_hosts2"]);
    assert!(files.starts_with(&expected), "{files:?}");
    assert!(files.contains(&PathBuf::from("/etc/ssh/ssh_known_hosts")));
    let user = User::new("UserKnownHostsFile ~/one ~/two\nGlobalKnownHostsFile none\n");
    let files = user.target("ssh://host/x").known_hosts_files();
    assert_eq!(files, user.in_home(&["one", "two"]));
}

#[test]
fn the_configuration_decides_about_unknown_servers() {
    for (setting, expected) in [
        ("", UnknownHost::Ask),
        ("StrictHostKeyChecking ask", UnknownHost::Ask),
        ("StrictHostKeyChecking Yes", UnknownHost::Refuse),
        ("StrictHostKeyChecking accept-new", UnknownHost::Accept),
        ("StrictHostKeyChecking no", UnknownHost::Accept),
    ] {
        let target = User::new(setting).target("ssh://host/x");
        assert_eq!(target.unknown_host(), expected, "{setting}");
    }
}

#[test]
fn a_connection_goes_through_the_servers_of_a_proxy_jump() {
    let user = User::new(
        "Host inside\n  ProxyJump git@one:2222,two,ssh://[::1]:23\n\
         Host two\n  HostName second\n  User second-user\n\
         Host direct\n  ProxyJump none\n  ProxyCommand none\n\
         Host command\n  ProxyCommand nc %h %p\n",
    );
    let jumps = user.target("inside:x").jumps().expect("valid servers");
    let jumps = jumps
        .into_iter()
        .map(|jump| (jump.user, jump.address))
        .collect::<Vec<_>>();
    assert_eq!(
        jumps,
        [
            ("git".to_owned(), address("one", 2222)),
            ("second-user".to_owned(), address("second", 22)),
            ("local".to_owned(), address("::1", 23)),
        ],
    );
    assert!(user.target("direct:x").jumps().expect("none").is_empty());
    let error = user
        .target("command:x")
        .jumps()
        .err()
        .expect("not supported");
    assert!(error.to_string().contains("ProxyCommand"), "{error}");
}
