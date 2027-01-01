use super::{Keeper, add_line, read_lines};
use crate::user::User;
use gitgrs_custom_action::InputHistory;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{fs, os::unix::fs::symlink, path::Path};

#[test]
fn a_file_is_found_from_where_the_user_would_look() {
    let user = User {
        home: "/home/me".into(),
        config_file: None,
        dictionaries: gitgrs_spelling::Places::default(),
    };
    let keeper = |file: &str| {
        let history = InputHistory::File(file.to_owned());
        Keeper::new(&history, "a".to_owned(), Path::new("/work"), &user)
    };
    for (file, expected) in [("~/x", "/home/me/x"), ("x/y", "/work/x/y"), ("/x", "/x")] {
        assert_eq!(keeper(file), Keeper::File(expected.into()), "{file}");
    }
}

#[test]
fn a_line_is_added_to_a_file_that_may_be_a_link() {
    let home = Fixture::empty_directory();
    home.write("real/inputs", "one\ntwo\n");
    symlink(home.join("real/inputs"), home.join("link")).expect("make a link");
    add_line(&home.join("link"), "one").expect("add a line");
    assert_eq!(home.read("real/inputs"), b"two\none\n");
    assert!(home.join("link").is_symlink());
    add_line(&home.join("new/inputs"), "first").expect("add a line");
    assert_eq!(read_lines(&home.join("new/inputs")).unwrap(), ["first"]);
    assert!(read_lines(&home.join("missing")).unwrap().is_empty());
    fs::create_dir(home.join("directory")).expect("make a directory");
    assert!(read_lines(&home.join("directory")).is_err());
}
