use super::{Directories, UnknownHome, cache_directory, data_home};
use gitgrs_host::{EnvVar, HomeDir};
use pretty_assertions::assert_eq;
use std::{ffi::OsString, path::PathBuf};

/// What is in each of the directories that the specification names.
fn directories(config: &str, data: &str, state: &str) -> Directories {
    Directories {
        config: format!("{config}/gitgrs").into(),
        data: format!("{data}/gitgrs").into(),
        state: format!("{state}/gitgrs").into(),
        bookmarks: Some(format!("{data}/gitg/repositories.gbookmarks").into()),
    }
}

#[test]
fn the_files_are_below_the_home_directory() {
    struct Plain;
    impl EnvVar for Plain {
        fn var_os(_: &str) -> Option<OsString> {
            None
        }
    }
    impl HomeDir for Plain {
        fn home_dir() -> Option<PathBuf> {
            Some("/home/me".into())
        }
    }
    let expected = directories(
        "/home/me/.config",
        "/home/me/.local/share",
        "/home/me/.local/state",
    );
    assert_eq!(Directories::of_user::<Plain>(), Ok(expected));
}

#[test]
fn a_variable_moves_them_unless_it_is_relative() {
    struct Configured;
    impl EnvVar for Configured {
        fn var_os(name: &str) -> Option<OsString> {
            match name {
                "XDG_CONFIG_HOME" => Some("/configuration".into()),
                "XDG_DATA_HOME" => Some("relative".into()),
                "XDG_STATE_HOME" => Some(OsString::new()),
                _ => panic!("{name} says nothing about a directory"),
            }
        }
    }
    impl HomeDir for Configured {
        fn home_dir() -> Option<PathBuf> {
            Some("/home/me".into())
        }
    }
    let expected = directories(
        "/configuration",
        "/home/me/.local/share",
        "/home/me/.local/state",
    );
    assert_eq!(Directories::of_user::<Configured>(), Ok(expected));
}

#[test]
fn a_home_directory_is_needed_only_if_a_variable_is_missing() {
    struct Homeless;
    impl EnvVar for Homeless {
        fn var_os(_: &str) -> Option<OsString> {
            Some("/anywhere".into())
        }
    }
    impl HomeDir for Homeless {
        fn home_dir() -> Option<PathBuf> {
            None
        }
    }
    let anywhere = "/anywhere";
    let expected = directories(anywhere, anywhere, anywhere);
    assert_eq!(Directories::of_user::<Homeless>(), Ok(expected));

    struct Unset;
    impl EnvVar for Unset {
        fn var_os(name: &str) -> Option<OsString> {
            (name != "XDG_STATE_HOME").then(|| "/anywhere".into())
        }
    }
    impl HomeDir for Unset {
        fn home_dir() -> Option<PathBuf> {
            None
        }
    }
    assert_eq!(Directories::of_user::<Unset>(), Err(UnknownHome));
}

/// Only the names: nothing is read or written there.
#[test]
fn the_directories_of_this_computer_are_absolute() {
    let cache = cache_directory().expect("name the cache");
    assert!(cache.is_absolute(), "{cache:?}");
    assert!(cache.ends_with("gitgrs"), "{cache:?}");
    let data = data_home().expect("name the data");
    assert!(data.is_absolute(), "{data:?}");
}
