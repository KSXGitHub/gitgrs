use super::Place;
use crate::user::User;
use pretty_assertions::assert_eq;
use std::{
    ffi::OsStr,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

const HOME: &str = "/home/me";

fn user() -> User {
    User {
        home: HOME.into(),
        config_file: None,
        trash: None,
        dictionaries: gitgrs_spelling::Places::default(),
    }
}

fn typed(text: &str) -> Place {
    let mut place = Place::new("/elsewhere".into());
    place.edit(text.to_owned(), &user());
    place
}

#[test]
fn a_typed_path_is_a_directory_and_the_start_of_a_name() {
    for (text, directory, path) in [
        ("/", "/", "/"),
        ("/us", "/", "/us"),
        ("/usr/", "/usr", "/usr"),
        ("/usr/sh", "/usr", "/usr/sh"),
        ("/elsewhere/a", "/elsewhere", "/elsewhere/a"),
        ("~", HOME, HOME),
        ("~/src/a", "/home/me/src", "/home/me/src/a"),
        ("src/a", "/home/me/src", "/home/me/src/a"),
        ("a", HOME, "/home/me/a"),
        ("", HOME, HOME),
    ] {
        let place = typed(text);
        assert_eq!(place.directory(), Path::new(directory), "{text}");
        assert_eq!(place.path(), PathBuf::from(path), "{text}");
        assert_eq!(place.text(), text);
    }
}

#[test]
fn a_name_keeps_its_bytes() {
    let name = OsStr::from_bytes(b"caf\xe9");
    let mut place = Place::new("/a".into());
    place.choose(name);
    assert_eq!(place.text(), "/a/caf�");
    place.edit(place.text().to_owned(), &user());
    assert_eq!(place.path(), Path::new("/a").join(name));
    let mut inside = Place::new(place.path());
    inside.edit(format!("{}b", inside.text()), &user());
    assert_eq!(inside.path(), Path::new("/a").join(name).join("b"));
}

#[test]
fn only_what_is_typed_narrows_the_list() {
    let admits = |place: &Place, name: &str| place.admits(OsStr::new(name), false);
    let place = typed("/Sr");
    assert!(admits(&place, "src") && !admits(&place, "usr"));
    let mut chosen = Place::new("/".into());
    chosen.choose(OsStr::new("src"));
    assert!(admits(&chosen, "usr") && !admits(&chosen, ".git"));
    assert!(chosen.admits(OsStr::new(".git"), true));
    assert!(admits(&typed("/.g"), ".git"));
}

#[test]
fn a_name_is_completed_as_far_as_it_is_certain() {
    let complete = |text: &str, names: &[&str]| {
        let names = names.iter().map(|name| OsStr::new(*name));
        typed(text).completed(names)
    };
    assert_eq!(complete("/s", &["src"]).as_deref(), Some("/src/"));
    assert_eq!(
        complete("/s", &["src-a", "src-b"]).as_deref(),
        Some("/src-"),
    );
    assert_eq!(complete("/S", &["src"]).as_deref(), Some("/src/"));
    assert_eq!(complete("/t", &["thư", "thử"]).as_deref(), Some("/th"));
    assert_eq!(complete("/src-", &["src-a", "src-b"]), None);
    assert_eq!(complete("/s", &[]), None);
    assert_eq!(Place::new("/".into()).completed([OsStr::new("src")]), None);
}

#[test]
fn the_root_has_nothing_above_it() {
    let above = Place::new("/usr/share".into()).above().unwrap();
    assert_eq!(above.text(), "/usr/");
    assert_eq!(above.above().unwrap().above(), None);
}
