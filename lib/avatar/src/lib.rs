//! The pictures that people have at Gravatar and at the forges that give out addresses
//! which receive no mail, and copies of them on the disk.
//!
//! Whoever asks for a picture tells the server whose commits are being read, so that the
//! user has to allow it first. No server is asked because a commit names it: there is a
//! fixed list.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use fetch::FetchError;
pub use key::AvatarKey;

use derive_more::{Display, Error};
use gitgrs_settings::{UnknownHome, cache_directory};
use rest::Rests;
use servers::Servers;
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

mod answer;
mod fetch;
mod key;
mod rest;
mod servers;
mod take;

/// People change their pictures, and get one that they did not have.
const FRESH: Duration = Duration::from_hours(7 * 24);

/// Finds the pictures of people.
#[derive(Clone, Debug)]
pub struct Avatars {
    servers: Servers,
    directory: PathBuf,
    rests: Arc<Rests>,
}

#[derive(Debug, Display, Error)]
#[display("The picture could not be kept: {_0}")]
pub struct KeepError(io::Error);

#[derive(Debug)]
pub struct Found {
    /// The bytes of a PNG or a JPEG, or nothing if the person has no picture.
    pub picture: Option<Vec<u8>>,
    /// Why there is no copy of it for the next time.
    pub problem: Option<KeepError>,
}

impl Avatars {
    /// The ones of the real servers, with copies in the cache directory of the user.
    ///
    /// # Errors
    ///
    /// If the home directory of the user is not known.
    pub fn of_user() -> Result<Self, UnknownHome> {
        let directory = cache_directory()?.join("avatars");
        Ok(Self::with(Servers::real(), directory))
    }

    /// The ones of a server that stands for all of them, with the copies in `directory`.
    #[must_use]
    pub fn new(server: String, directory: PathBuf) -> Self {
        Self::with(Servers::all_at(server), directory)
    }

    fn with(servers: Servers, directory: PathBuf) -> Self {
        Self {
            servers,
            directory,
            rests: Arc::default(),
        }
    }

    /// Find the picture of a person. This waits for the server unless there is a copy.
    ///
    /// # Errors
    ///
    /// If the server does not answer, and there is not even an old copy.
    pub fn find(&self, key: &AvatarKey) -> Result<Found, FetchError> {
        let file = self.directory.join(key.to_string());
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
        match (self.ask(key), copy) {
            (Ok(picture), _) => Ok(Found {
                problem: keep(&file, picture.as_deref().unwrap_or_default()).err(),
                picture,
            }),
            (Err(_), Some(copy)) => Ok(kept(copy)),
            (Err(error), None) => Err(error),
        }
    }

    /// Ask the server, unless it has just turned down another question.
    fn ask(&self, key: &AvatarKey) -> Result<Option<Vec<u8>>, FetchError> {
        let service = key.0.service();
        if self.rests.is_resting(service, Instant::now()) {
            return Err(FetchError::Resting);
        }
        let answer = self.servers.find(&key.0);
        if let Err(FetchError::Status(403 | 429)) = answer {
            self.rests.begin(service, Instant::now());
        }
        answer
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
