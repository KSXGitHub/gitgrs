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
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The configuration file of the user, which applies to every repository. No repository
/// has to be open to change it.
#[derive(Clone, Debug)]
pub struct UserConfig {
    file: PathBuf,
    /// The files that git reads before this one, which wins over them.
    before: Vec<PathBuf>,
}

impl UserConfig {
    /// The file that git would change. There need not be one.
    pub fn of_user() -> ChangeResult<Self> {
        let options = open::Options::default();
        let path = |source| gix::config_path(source, &options);
        let file = super::choose_global(path(Source::User), path(Source::Git))?;
        let before = [Source::System, Source::Git]
            .map(path)
            .into_iter()
            .flatten();
        Ok(Self {
            before: before.filter(|other| *other != file).collect(),
            file,
        })
    }

    #[must_use]
    pub fn at(file: PathBuf) -> Self {
        Self {
            file,
            before: Vec::new(),
        }
    }

    /// What git takes for some keys outside of a repository.
    pub fn values<const COUNT: usize>(
        &self,
        keys: [&str; COUNT],
    ) -> ChangeResult<[Option<BString>; COUNT]> {
        let mut values = [const { None }; COUNT];
        let files = self.before.iter().chain([&self.file]);
        for file in files.filter(|file| file.exists()) {
            let config = read(file)?;
            for (value, key) in values.iter_mut().zip(keys) {
                *value = config.string(key).or(value.take());
            }
        }
        Ok(values)
    }

    /// Set some keys, or delete those whose value is blank. Either all of them change or none.
    pub fn set(&self, values: &[(&str, &BStr)]) -> ChangeResult<()> {
        let file_error = |source: io::Error| crate::ChangeError::File {
            path: self.file.clone(),
            source,
        };
        if let Some(directory) = self.file.parent() {
            fs::create_dir_all(directory).map_err(file_error)?;
        }
        let mut lock = lock::File::acquire(
            &self.file,
            Fail::Immediately,
            None,
            Default::default(),
            Some(&resolve_symlink),
        )
        .map_err(|error| lock_error(error, &self.file))?;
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

/// Read a file and those that it includes.
fn read(file: &Path) -> ChangeResult<File> {
    let home = std::env::home_dir();
    let options = init::Options {
        includes: includes::Options::follow_without_conditional(home.as_deref()),
        ..init::Options::default()
    };
    let mut config = File::from_path_no_includes(file.to_owned(), Source::User)?;
    config.resolve_includes(options)?;
    Ok(config)
}

#[cfg(test)]
mod tests;
