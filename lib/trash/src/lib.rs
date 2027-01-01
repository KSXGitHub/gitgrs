//! Moving files to the trash of the desktop, as the [specification] of freedesktop.org says.
//!
//! [specification]: https://specifications.freedesktop.org/trash-spec/latest/

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

use derive_more::{Display, Error, From};
use gitgrs_settings::{UnknownHome, data_home};
use jiff::ZonedDateTime;
use rustix::{
    fs::{CWD, RenameFlags, renameat_with},
    io::Errno,
    process::getuid,
};
use std::{
    ffi::OsString,
    fs::{self, DirBuilder, File, Metadata},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt},
    },
    path::{Path, PathBuf},
};

/// Others may not look into the trash.
const PRIVATE: u32 = 0o700;
/// What keeps users from deleting the files of each other in a directory that all may write to.
const STICKY: u32 = 0o1000;
/// How many files of the same name can be in the trash.
const MOST_NAMESAKES: usize = 10_000;

/// Where the user finds what has been thrown away.
#[derive(Clone, Debug)]
pub struct Trash {
    /// The one for the files on the same disk as the home directory.
    home: PathBuf,
}

/// Why something is still where it was.
#[derive(Debug, Display, Error, From)]
#[non_exhaustive]
pub enum TrashError {
    #[display("it has no name that it could be found by")]
    Nameless,
    #[display("{} cannot serve as a trash, because others can change it", _0.display())]
    #[from(skip)]
    #[error(ignore)]
    Unsafe(PathBuf),
    #[display("the trash holds too many files of this name")]
    TooMany,
    Io(io::Error),
}

impl Trash {
    /// # Errors
    ///
    /// If the home directory of the user is not known.
    pub fn of_user() -> Result<Self, UnknownHome> {
        Ok(Self::new(data_home()?.join("Trash")))
    }

    /// The trash in another directory, which is created once it is needed.
    #[must_use]
    pub fn new(home: PathBuf) -> Self {
        Self { home }
    }

    /// Move a file or a directory to the trash of the disk that it is on. A link is moved
    /// itself. Nothing is copied from one disk to another, which could take for ever.
    ///
    /// # Errors
    ///
    /// If that is not possible. The file is where it was then.
    pub fn put(&self, path: &Path) -> Result<(), TrashError> {
        let name = path.file_name().ok_or(TrashError::Nameless)?;
        let parent = path.parent().filter(|parent| *parent != Path::new(""));
        let parent = fs::canonicalize(parent.unwrap_or(Path::new(".")))?;
        let path = parent.join(name);
        let device = fs::metadata(&parent)?.dev();
        DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE)
            .create(&self.home)?;
        if fs::metadata(&self.home)?.dev() == device {
            return store(&self.home, &path, &note(&path, &ZonedDateTime::now()));
        }
        let top = top_of_disk(&parent, device);
        let inside = path.strip_prefix(top).unwrap_or(&path);
        let trash = trash_at(top, getuid().as_raw())?;
        store(&trash, &path, &note(inside, &ZonedDateTime::now()))
    }
}

/// The directory that the disk is mounted at.
fn top_of_disk(directory: &Path, device: u64) -> &Path {
    let is_same =
        |directory: &&Path| fs::metadata(directory).is_ok_and(|metadata| metadata.dev() == device);
    let above = directory.ancestors().take_while(is_same);
    above.last().unwrap_or(directory)
}

/// The trash of a user on a disk. The administrator may have made one place for all users.
fn trash_at(top: &Path, user: u32) -> Result<PathBuf, TrashError> {
    let common = top.join(".Trash");
    let is_usable = |metadata: Metadata| metadata.is_dir() && metadata.mode() & STICKY != 0;
    if fs::symlink_metadata(&common).is_ok_and(is_usable) {
        let own = common.join(user.to_string());
        if make_private(&own, user).is_ok() {
            return Ok(own);
        }
    }
    let own = top.join(format!(".Trash-{user}"));
    make_private(&own, user)?;
    Ok(own)
}

/// Create a directory unless it is there. Somebody else could have put one there, or a link,
/// to get at the files.
fn make_private(directory: &Path, user: u32) -> Result<(), TrashError> {
    match DirBuilder::new().mode(PRIVATE).create(directory) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error.into()),
        _ => {}
    }
    let found = fs::symlink_metadata(directory)?;
    if found.is_dir() && found.uid() == user && found.mode() & 0o022 == 0 {
        Ok(())
    } else {
        Err(TrashError::Unsafe(directory.to_owned()))
    }
}

/// Move a file into a trash, along with the [`note`] about it.
fn store(trash: &Path, path: &Path, text: &str) -> Result<(), TrashError> {
    let (files, notes) = (trash.join("files"), trash.join("info"));
    for directory in [&files, &notes] {
        DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE)
            .create(directory)?;
    }
    let name = path.file_name().ok_or(TrashError::Nameless)?;
    for number in 1..=MOST_NAMESAKES {
        let name = numbered(name.to_owned(), number);
        let mut note_name = name.clone();
        note_name.push(".trashinfo");
        let note = notes.join(note_name);
        // The note comes first, and so reserves the name.
        let mut file = match File::create_new(&note) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        };
        let written = file.write_all(text.as_bytes());
        let moved = written.and_then(|()| move_to(path, &files.join(name)));
        let Err(error) = moved else {
            return Ok(());
        };
        // A note without a file would confuse a file manager.
        drop(fs::remove_file(note));
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error.into());
        }
    }
    Err(TrashError::TooMany)
}

fn numbered(name: OsString, number: usize) -> OsString {
    let mut name = name;
    if number > 1 {
        name.push(format!(".{number}"));
    }
    name
}

/// Move a file without replacing another one.
fn move_to(from: &Path, to: &Path) -> io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Some file systems do not know how.
        Err(Errno::INVAL | Errno::NOSYS) => {
            if fs::symlink_metadata(to).is_ok() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(from, to)
        }
        result => Ok(result?),
    }
}

/// What says where a file was, and when it was thrown away.
fn note(path: &Path, now: &ZonedDateTime) -> String {
    let mut encoded = String::new();
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    let date = now.strftime("%Y-%m-%dT%H:%M:%S");
    format!("[Trash Info]\nPath={encoded}\nDeletionDate={date}\n")
}

#[cfg(test)]
mod tests;
