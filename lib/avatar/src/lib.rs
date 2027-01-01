//! The pictures that people have at gravatar.com, and copies of them on the disk.
//!
//! Whoever asks for a picture tells the server whose commits are being read, so that the
//! user has to allow it first.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use fetch::FetchError;

use derive_more::{Display, Error};
use fetch::fetch;
use gitgrs_settings::{UnknownHome, cache_directory};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;

mod fetch;

const SERVER: &str = "https://www.gravatar.com/avatar";
/// How wide and high a picture should be. It is drawn smaller, except on a dense screen.
const SIDE: u32 = 128;
/// People change their pictures, and get one that they did not have.
const FRESH: Duration = Duration::from_hours(7 * 24);

/// Finds the pictures of people.
#[derive(Clone, Debug)]
pub struct Avatars {
    server: String,
    directory: PathBuf,
}

/// What the picture of a person is called. It is the same for every way to write their
/// e-mail address.
#[derive(Clone, Debug, Display, Eq, Hash, PartialEq)]
pub struct AvatarKey(String);

#[derive(Debug, Display, Error)]
#[display("The picture could not be kept: {_0}")]
pub struct KeepError(io::Error);

impl AvatarKey {
    /// Nothing for an empty address.
    #[must_use]
    pub fn of(email: &str) -> Option<Self> {
        let email = email.trim().to_lowercase();
        (!email.is_empty()).then(|| Self(format!("{:x}", md5::compute(email))))
    }
}

/// What was found.
#[derive(Debug)]
pub struct Found {
    /// The bytes of a PNG or a JPEG, or nothing if the person has no picture.
    pub picture: Option<Vec<u8>>,
    /// Why there is no copy of it for the next time.
    pub problem: Option<KeepError>,
}

impl Avatars {
    /// The ones of gravatar.com, with copies in the cache directory of the user.
    ///
    /// # Errors
    ///
    /// If the home directory of the user is not known.
    pub fn of_user() -> Result<Self, UnknownHome> {
        let directory = cache_directory()?.join("avatars");
        Ok(Self::new(SERVER.to_owned(), directory))
    }

    /// The ones of another server, with the copies in `directory`.
    #[must_use]
    pub fn new(server: String, directory: PathBuf) -> Self {
        Self { server, directory }
    }

    /// Find the picture of a person. This waits for the server unless there is a copy.
    ///
    /// # Errors
    ///
    /// If the server does not answer, and there is not even an old copy.
    pub fn find(&self, key: &AvatarKey) -> Result<Found, FetchError> {
        let file = self.directory.join(&key.0);
        let copy = fs::read(&file).ok();
        let kept = |copy: Vec<u8>| Found {
            // An empty file says that there is no picture.
            picture: Some(copy).filter(|copy| !copy.is_empty()),
            problem: None,
        };
        if let Some(copy) = &copy
            && is_fresh(&file)
        {
            return Ok(kept(copy.clone()));
        }
        let url = format!("{}/{key}?s={SIDE}&d=404", self.server);
        match (fetch(&url), copy) {
            (Ok(picture), _) => Ok(Found {
                problem: keep(&file, picture.as_deref().unwrap_or_default()).err(),
                picture,
            }),
            (Err(_), Some(copy)) => Ok(kept(copy)),
            (Err(error), None) => Err(error),
        }
    }
}

fn is_fresh(file: &Path) -> bool {
    let changed = fs::metadata(file).and_then(|metadata| metadata.modified());
    let Ok(changed) = changed else {
        return false;
    };
    // A time that is still to come has no age.
    changed.elapsed().is_ok_and(|age| age < FRESH)
}

fn keep(file: &Path, bytes: &[u8]) -> Result<(), KeepError> {
    let directory = file.parent().unwrap_or(Path::new("/"));
    let write = || {
        fs::create_dir_all(directory)?;
        let mut new = NamedTempFile::new_in(directory)?;
        new.write_all(bytes)?;
        new.persist(file)?;
        Ok(())
    };
    write().map_err(KeepError)
}

#[cfg(test)]
mod tests;
