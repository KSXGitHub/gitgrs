use super::UserConfig;
use crate::ChangeError;
use bstr::ByteSlice;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

const KEYS: [&str; 2] = ["user.name", "user.email"];

fn values(config: &UserConfig) -> [Option<String>; 2] {
    let values = config.values(KEYS).unwrap();
    values.map(|value| value.map(|value| value.to_string()))
}

fn set(config: &UserConfig, name: &str, email: &str) -> Result<(), ChangeError> {
    config.set(&[("user.name", name.into()), ("user.email", email.into())])
}

#[test]
fn a_missing_file_is_created() {
    let home = Fixture::empty_directory();
    let config = UserConfig::at(home.join("new/config"));
    assert_eq!(values(&config), [None, None]);
    set(&config, "Nguyễn A", "a@example.com").unwrap();
    let in_file = home.git(["config", "--file", "new/config", "user.name"]);
    assert_eq!(in_file, "Nguyễn A");
    assert_eq!(
        values(&config),
        ["Nguyễn A", "a@example.com"].map(|value| Some(value.to_owned())),
    );
}

#[test]
fn what_else_is_in_the_file_stays() {
    let home = Fixture::empty_directory();
    home.write(
        "config",
        "# mine\n[user]\n\tname = A\n[core]\n\teditor = vi\n",
    );
    set(&UserConfig::at(home.join("config")), "", "b").unwrap();
    assert_eq!(
        home.read("config").as_bstr(),
        "# mine\n[user]\n\temail = b\n[core]\n\teditor = vi\n",
    );
}

#[test]
fn a_linked_file_stays_a_link_with_the_same_permissions() {
    let home = Fixture::empty_directory();
    home.write("dotfiles/config", "");
    let private = fs::Permissions::from_mode(0o600);
    fs::set_permissions(home.join("dotfiles/config"), private).unwrap();
    symlink("dotfiles/config", home.join("config")).unwrap();
    set(&UserConfig::at(home.join("config")), "A", "").unwrap();
    assert!(home.join("config").is_symlink());
    assert_eq!(
        home.read("dotfiles/config").as_bstr(),
        "[user]\n\tname = A\n",
    );
    let mode = fs::metadata(home.join("dotfiles/config")).unwrap();
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
}

#[test]
fn an_included_file_is_read() {
    let home = Fixture::empty_directory();
    home.write("config", "[include]\n\tpath = other\n");
    home.write("other", "[user]\n\tname = A\n");
    let config = UserConfig::at(home.join("config"));
    assert_eq!(values(&config), [Some("A".to_owned()), None]);
}

/// Somebody with a name in the XDG directory can have a file in the home directory as well.
#[test]
fn a_value_of_an_earlier_file_counts_until_the_last_one_has_another() {
    let home = Fixture::empty_directory();
    home.write("xdg", "[user]\n\tname = X\n\temail = x@example.com\n");
    home.write(
        "last",
        "[safe]\n\tdirectory = *\n[user]\n\temail = y@example.com\n",
    );
    let config = UserConfig {
        file: home.join("last"),
        before: vec![home.join("missing"), home.join("xdg")],
    };
    let both = |name: &str, email: &str| [name, email].map(|value| Some(value.to_owned()));
    assert_eq!(values(&config), both("X", "y@example.com"));
    set(&config, "Z", "").unwrap();
    assert_eq!(values(&config), both("Z", "x@example.com"));
    assert!(home.read("xdg").contains_str("name = X"));
}

#[test]
fn a_file_that_cannot_be_changed_is_left_alone() {
    let home = Fixture::empty_directory();
    home.write("config", "[user\n");
    let config = UserConfig::at(home.join("config"));
    assert!(config.values(KEYS).is_err());
    assert!(set(&config, "A", "b").is_err());
    assert_eq!(home.read("config").as_bstr(), "[user\n");
    home.write("config", "");
    home.write("config.lock", "");
    let outcome = set(&config, "A", "b");
    assert!(
        matches!(&outcome, Err(ChangeError::ConfigLocked(path)) if path.ends_with("config.lock")),
        "{outcome:?}",
    );
}
