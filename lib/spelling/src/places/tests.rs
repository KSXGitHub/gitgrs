use super::Places;
use crate::Language;
use gitgrs_host::{EnvVar, HomeDir};
use pretty_assertions::assert_eq;
use std::{ffi::OsString, fs, path::PathBuf};
use tempfile::TempDir;

fn language(name: &str) -> Language {
    Language::named(name).expect("a valid name")
}

fn install(directory: &TempDir, below: &str, names: &[&str]) -> PathBuf {
    let directory = directory.path().join(below);
    fs::create_dir_all(&directory).expect("make the directory");
    for name in names {
        fs::write(directory.join(name), "").expect("write the file");
    }
    directory
}

fn chosen(names: &[&str], locale: Option<&str>, wanted: Option<&str>) -> Option<String> {
    let root = TempDir::new().expect("make a directory");
    let files: Vec<String> = names
        .iter()
        .flat_map(|name| [format!("{name}.aff"), format!("{name}.dic")])
        .collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let directory = install(&root, "", &files);
    let places = Places::new(vec![directory], locale.map(language));
    let installed = places.installed();
    let wanted = wanted.map(language);
    let chosen = places.choose(&installed, wanted.as_ref());
    chosen.map(|chosen| chosen.language.to_string())
}

#[test]
fn a_dictionary_is_two_files() {
    let root = TempDir::new().expect("make a directory");
    let first = install(
        &root,
        "first",
        &["vi_VN.aff", "vi_VN.dic", "de_DE.aff", "fr.dic", "README"],
    );
    let second = install(
        &root,
        "second",
        &[
            "vi_VN.aff",
            "vi_VN.dic",
            "de_DE.aff",
            "de_DE.dic",
            "hyph_de.aff",
            "hyph_de.dic",
        ],
    );
    let missing = root.path().join("missing");
    let places = Places::new(vec![missing, first.clone(), second.clone()], None);
    let installed = places.installed();
    let found: Vec<_> = installed
        .iter()
        .map(|found| (found.language.to_string(), found.words.clone()))
        .collect();
    let expected = [
        ("de_DE".to_owned(), second.join("de_DE.dic")),
        ("vi_VN".to_owned(), first.join("vi_VN.dic")),
    ];
    assert_eq!(found, expected);
}

#[test]
fn the_dictionary_is_the_closest_one_that_is_there() {
    let all = ["de_AT", "en_GB", "en_US", "vi_VN"];
    for (locale, wanted, expected) in [
        (Some("vi_VN"), None, "vi_VN"),
        (Some("vi_VN"), Some("en_GB"), "en_GB"),
        (Some("de_DE"), None, "de_AT"),
        (Some("vi_VN"), Some("de_DE"), "de_AT"),
        (Some("vi_VN"), Some("fr_FR"), "vi_VN"),
        (Some("fr_FR"), None, "en_US"),
        (None, None, "en_US"),
    ] {
        assert_eq!(chosen(&all, locale, wanted).as_deref(), Some(expected));
    }
    assert_eq!(chosen(&["en_GB"], None, None).as_deref(), Some("en_GB"));
    assert_eq!(chosen(&["vi_VN"], Some("fr_FR"), None), None);
    assert_eq!(chosen(&[], Some("en_US"), Some("en_US")), None);
}

/// A system that says all there is to say.
struct Configured;

impl EnvVar for Configured {
    fn var_os(name: &str) -> Option<OsString> {
        let value = match name {
            "XDG_DATA_HOME" => "/data",
            "XDG_DATA_DIRS" => "/opt/share:relative:/usr/share",
            "LC_ALL" => "",
            "LC_MESSAGES" => "de_DE.UTF-8",
            "LANG" => "fr_FR.UTF-8",
            _ => return None,
        };
        Some(value.into())
    }
}

impl HomeDir for Configured {
    fn home_dir() -> Option<PathBuf> {
        Some("/home/user".into())
    }
}

struct Bare;

impl EnvVar for Bare {
    fn var_os(_: &str) -> Option<OsString> {
        None
    }
}

impl HomeDir for Bare {
    fn home_dir() -> Option<PathBuf> {
        Some("/home/user".into())
    }
}

fn paths(paths: &[&str]) -> Vec<PathBuf> {
    paths.iter().map(PathBuf::from).collect()
}

#[test]
fn the_environment_says_where_to_look() {
    let places = Places::of_user_on::<Configured>();
    let expected = [
        "/data/hunspell",
        "/data/myspell",
        "/opt/share/hunspell",
        "/opt/share/myspell",
        "/usr/share/hunspell",
        "/usr/share/myspell",
        "/usr/share/myspell/dicts",
    ];
    assert_eq!(places.directories(), paths(&expected));
    assert_eq!(places.locale, Some(language("de_DE")));
}

#[test]
fn a_bare_environment_has_the_usual_places() {
    let places = Places::of_user_on::<Bare>();
    let expected = [
        "/home/user/.local/share/hunspell",
        "/home/user/.local/share/myspell",
        "/usr/local/share/hunspell",
        "/usr/local/share/myspell",
        "/usr/share/hunspell",
        "/usr/share/myspell",
        "/usr/share/myspell/dicts",
    ];
    assert_eq!(places.directories(), paths(&expected));
    assert_eq!(places.locale, None);
}

#[test]
fn this_computer_has_the_usual_places() {
    let places = Places::of_user();
    for usual in paths(&["/usr/share/hunspell", "/usr/share/myspell"]) {
        assert!(places.directories().contains(&usual), "{places:?}");
    }
}
