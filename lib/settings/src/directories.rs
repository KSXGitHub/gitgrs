use derive_more::{Display, Error};
use gitgrs_host::{EnvVar, HomeDir, Host};
use std::path::PathBuf;

/// Where the files are.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Directories {
    pub(crate) config: PathBuf,
    pub(crate) data: PathBuf,
    pub(crate) state: PathBuf,
    /// The projects that Gitg knows, which are ours to start with.
    pub(crate) bookmarks: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Display, Eq, Error, PartialEq)]
#[display("the home directory is not known")]
pub struct UnknownHome;

impl Directories {
    /// Where the [XDG Base Directory Specification][spec] says.
    ///
    /// [spec]: https://specifications.freedesktop.org/basedir-spec/latest/
    pub(crate) fn of_user<Sys: EnvVar + HomeDir>() -> Result<Self, UnknownHome> {
        let config = directory::<Sys>("XDG_CONFIG_HOME", ".config")?;
        let data = directory::<Sys>("XDG_DATA_HOME", ".local/share")?;
        let state = directory::<Sys>("XDG_STATE_HOME", ".local/state")?;
        Ok(Self {
            config: config.join("gitgrs"),
            bookmarks: Some(data.join("gitg/repositories.gbookmarks")),
            data: data.join("gitgrs"),
            state: state.join("gitgrs"),
        })
    }
}

/// Where to keep what can be made or fetched again.
///
/// # Errors
///
/// If the home directory of the user is not known.
pub fn cache_directory() -> Result<PathBuf, UnknownHome> {
    Ok(directory::<Host>("XDG_CACHE_HOME", ".cache")?.join("gitgrs"))
}

/// Where the programs of the user keep their files, each in a directory of its own.
///
/// # Errors
///
/// If the home directory of the user is not known.
pub fn data_home() -> Result<PathBuf, UnknownHome> {
    directory::<Host>("XDG_DATA_HOME", ".local/share")
}

/// The directory that a variable names, or else one below the home directory.
fn directory<Sys: EnvVar + HomeDir>(variable: &str, below: &str) -> Result<PathBuf, UnknownHome> {
    let named = Sys::var_os(variable).map(PathBuf::from);
    // The specification has relative paths ignored.
    let named = named.filter(|directory| directory.is_absolute());
    let directory = named.or_else(|| Some(Sys::home_dir()?.join(below)));
    directory.ok_or(UnknownHome)
}

#[cfg(test)]
mod tests;
