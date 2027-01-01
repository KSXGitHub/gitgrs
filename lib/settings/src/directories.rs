use derive_more::{Display, Error};
use gitgrs_host::{EnvVar, HomeDir};
use std::path::PathBuf;

/// Where the files are.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Directories {
    pub(crate) config: PathBuf,
    pub(crate) data: PathBuf,
    pub(crate) state: PathBuf,
}

#[derive(Clone, Copy, Debug, Display, Eq, Error, PartialEq)]
#[display("the home directory is not known")]
pub struct UnknownHome;

impl Directories {
    /// Where the [XDG Base Directory Specification][spec] says.
    ///
    /// [spec]: https://specifications.freedesktop.org/basedir-spec/latest/
    pub(crate) fn of_user<Sys: EnvVar + HomeDir>() -> Result<Self, UnknownHome> {
        Ok(Self {
            config: directory::<Sys>("XDG_CONFIG_HOME", ".config")?,
            data: directory::<Sys>("XDG_DATA_HOME", ".local/share")?,
            state: directory::<Sys>("XDG_STATE_HOME", ".local/state")?,
        })
    }
}

/// The directory of gitgrs in the one that a variable names, or else in one below the home
/// directory.
fn directory<Sys: EnvVar + HomeDir>(variable: &str, below: &str) -> Result<PathBuf, UnknownHome> {
    let named = Sys::var_os(variable).map(PathBuf::from);
    // The specification has relative paths ignored.
    let named = named.filter(|directory| directory.is_absolute());
    let directory = named.or_else(|| Some(Sys::home_dir()?.join(below)));
    let directory = directory.ok_or(UnknownHome)?;
    Ok(directory.join("gitgrs"))
}

#[cfg(test)]
mod tests;
