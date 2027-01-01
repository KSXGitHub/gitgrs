use super::{Directories, UnknownHome};
use gitgrs_host::{EnvVar, HomeDir};
use pretty_assertions::assert_eq;
use std::{ffi::OsString, path::PathBuf};

fn directories(config: &str, data: &str, state: &str) -> Directories {
    Directories {
        config: config.into(),
        data: data.into(),
        state: state.into(),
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
        "/home/me/.config/gitgrs",
        "/home/me/.local/share/gitgrs",
        "/home/me/.local/state/gitgrs",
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
        "/configuration/gitgrs",
        "/home/me/.local/share/gitgrs",
        "/home/me/.local/state/gitgrs",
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
    let anywhere = "/anywhere/gitgrs";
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
