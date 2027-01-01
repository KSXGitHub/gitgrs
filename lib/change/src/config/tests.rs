use super::{ConfigFile, set_config_value};
use crate::{
    ChangeError,
    testing::{new_fixture, open},
};
use bstr::ByteSlice;
use command_extra::CommandExtra;
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use pretty_assertions::assert_eq;
use std::{env, path::Path, process::Command};

const CONFIG: &str = r#"# mine
[user]
	name = A U Thor ; who
	email = author@example.com
[other "a.b"]
	key = 1
	key = 2
"#;

fn configured() -> Fixture {
    let fixture = new_fixture();
    fixture.write(".git/config", CONFIG);
    fixture
}

fn set(fixture: &Fixture, key: &str, value: &str) -> Result<(), ChangeError> {
    set_config_value(&open(fixture), ConfigFile::Local, key, value.into())
}

fn config(fixture: &Fixture) -> String {
    String::from_utf8(fixture.read(".git/config")).unwrap()
}

#[test]
fn a_value_is_replaced_without_touching_the_rest_of_the_file() {
    let fixture = configured();
    set(&fixture, "user.name", " Nguyễn \"A\" \n").unwrap();
    assert_eq!(fixture.git(["config", "user.name"]), r#"Nguyễn "A""#);
    let expected = CONFIG.replace("A U Thor", r#"Nguyễn \"A\""#);
    assert_eq!(config(&fixture), expected);
}

#[test]
fn a_new_key_goes_to_its_section() {
    let fixture = configured();
    set(&fixture, "user.signingKey", "key").unwrap();
    set(&fixture, "gitg.main-remote", "origin").unwrap();
    set(&fixture, "other.a.b.new", "3").unwrap();
    assert_eq!(fixture.git(["config", "user.signingkey"]), "key");
    assert_eq!(fixture.git(["config", "gitg.main-remote"]), "origin");
    assert_eq!(fixture.git(["config", "other.a.b.new"]), "3");
    assert_eq!(config(&fixture).matches("[user]").count(), 1);
}

#[test]
fn an_empty_value_deletes_the_key_and_the_section_that_it_leaves_empty() {
    let fixture = configured();
    set(&fixture, "user.email", " \t").unwrap();
    assert_eq!(
        config(&fixture),
        CONFIG.replace("\temail = author@example.com\n", ""),
    );
    set(&fixture, "other.a.b.key", "").unwrap();
    assert!(!config(&fixture).contains("other"));
    set(&fixture, "no.such.key", "").unwrap();
}

#[test]
fn a_section_with_a_comment_outlives_its_last_key() {
    let fixture = configured();
    fixture.write(".git/config", "[user]\n\t# mine\n\tname = A\n");
    set(&fixture, "user.name", "").unwrap();
    assert_eq!(config(&fixture), "[user]\n\t# mine\n");
}

#[test]
fn a_key_that_git_rejects_is_rejected() {
    let fixture = configured();
    for key in [
        "",
        "user",
        ".name",
        "user.",
        "us er.name",
        "user.1name",
        "user.na_me",
        "a.b\nc.d",
    ] {
        let outcome = set(&fixture, key, "x");
        assert!(
            matches!(&outcome, Err(ChangeError::InvalidKey(named)) if named == key),
            "{key}",
        );
    }
    assert_eq!(config(&fixture), CONFIG);
}

#[test]
fn a_file_that_another_program_is_changing_is_left_alone() {
    let fixture = configured();
    fixture.write(".git/config.lock", "");
    let outcome = set(&fixture, "user.name", "x");
    assert!(
        matches!(&outcome, Err(ChangeError::ConfigLocked(path)) if path.ends_with("config.lock")),
    );
    assert_eq!(config(&fixture), CONFIG);
}

const DIRECTORY: &str = "GITGRS_TEST_DIRECTORY";

/// Run [`set_the_global_name`] with a home directory of its own.
fn in_home(fixture: &Fixture) {
    let status = Command::new(env::current_exe().unwrap())
        .with_args(["--exact", "config::tests::set_the_global_name", "--ignored"])
        .without_env("GIT_CONFIG_GLOBAL")
        .with_env("HOME", fixture.path())
        .with_env("XDG_CONFIG_HOME", fixture.join("xdg"))
        .with_env(DIRECTORY, fixture.path())
        .output()
        .unwrap();
    assert!(status.status.success(), "{}", status.stdout.as_bstr());
}

#[test]
#[ignore = "needs the environment that another test gives it"]
fn set_the_global_name() {
    let directory = env::var_os(DIRECTORY).unwrap();
    let repository = Repository::open(Path::new(&directory)).unwrap();
    set_config_value(
        &repository,
        ConfigFile::Global,
        "user.name",
        b"global".into(),
    )
    .unwrap();
}

#[test]
fn the_global_file_is_the_one_that_the_user_has() {
    let expected = b"[user]\n\tname = global\n";
    let fixture = new_fixture();
    in_home(&fixture);
    assert_eq!(fixture.read(".gitconfig").as_bstr(), expected.as_bstr());
    let fixture = new_fixture();
    fixture.write("xdg/git/config", "");
    in_home(&fixture);
    assert_eq!(fixture.read("xdg/git/config").as_bstr(), expected.as_bstr());
    assert!(!fixture.join(".gitconfig").exists());
}
