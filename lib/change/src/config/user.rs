use super::{edit, lock_error};
use crate::ChangeResult;
use bstr::{BStr, BString};
use gix::{
    config::{
        File, Source,
        file::{Metadata, includes, init},
    },
    lock::{
        self,
        acquire::{Fail, resolve_symlink},
    },
    open,
};
use std::{fs, io, path::PathBuf};

/// The configuration file of the user, which applies to every repository. No repository
/// has to be open to change it.
#[derive(Clone, Debug)]
pub struct UserConfig(PathBuf);

impl UserConfig {
    /// The file that git would change. There need not be one.
    pub fn of_user() -> ChangeResult<Self> {
        let options = open::Options::default();
        let in_home = gix::config_path(Source::User, &options);
        let in_xdg = gix::config_path(Source::Git, &options);
        Ok(Self(super::choose_global(in_home, in_xdg)?))
    }

    #[must_use]
    pub fn at(file: PathBuf) -> Self {
        Self(file)
    }

    /// The values of some keys in the file and in those that it includes.
    pub fn values<const COUNT: usize>(
        &self,
        keys: [&str; COUNT],
    ) -> ChangeResult<[Option<BString>; COUNT]> {
        if !self.0.exists() {
            return Ok([const { None }; COUNT]);
        }
        let home = std::env::home_dir();
        let options = init::Options {
            includes: includes::Options::follow_without_conditional(home.as_deref()),
            ..init::Options::default()
        };
        let mut config = File::from_path_no_includes(self.0.clone(), Source::User)?;
        config.resolve_includes(options)?;
        Ok(keys.map(|key| config.string(key)))
    }

    /// Set some keys, or delete those whose value is blank. Either all of them change or none.
    pub fn set(&self, values: &[(&str, &BStr)]) -> ChangeResult<()> {
        let file_error = |source: io::Error| crate::ChangeError::File {
            path: self.0.clone(),
            source,
        };
        if let Some(directory) = self.0.parent() {
            fs::create_dir_all(directory).map_err(file_error)?;
        }
        let mut lock = lock::File::acquire(
            &self.0,
            Fail::Immediately,
            None,
            Default::default(),
            Some(&resolve_symlink),
        )
        .map_err(|error| lock_error(error, &self.0))?;
        let file = lock.resource_path();
        let mut config = if file.exists() {
            let permissions = fs::metadata(&file).map_err(file_error)?.permissions();
            lock.with_mut(|lock| lock.set_permissions(permissions))
                .map_err(file_error)?;
            File::from_path_no_includes(file, Source::User)?
        } else {
            File::new(Metadata::from(Source::User))
        };
        edit(&mut config, values)?;
        config.write_to(&mut lock).map_err(file_error)?;
        lock.commit().map_err(|error| file_error(error.error))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
