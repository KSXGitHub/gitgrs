use crate::Host;
use std::{env, ffi::OsString, path::PathBuf};

pub trait EnvVar {
    fn var_os(name: &str) -> Option<OsString>;
}

pub trait HomeDir {
    fn home_dir() -> Option<PathBuf>;
}

impl EnvVar for Host {
    fn var_os(name: &str) -> Option<OsString> {
        env::var_os(name)
    }
}

impl HomeDir for Host {
    fn home_dir() -> Option<PathBuf> {
        env::home_dir()
    }
}
