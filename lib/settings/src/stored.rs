use derive_more::{Display, Error};
use gitgrs_host::{
    FsCanonicalize, FsCopy, FsLock, FsOpen, FsReadToString, FsRemoveFile, FsRename, FsSyncAll, Host,
};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{DirBuilder, OpenOptions, Permissions},
    io::{self, ErrorKind, Write},
    iter::once,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// The mode of a new directory, which the XDG Base Directory Specification sets.
const PRIVATE_DIRECTORY: u32 = 0o700;

/// The mode of a new file, which may hold a commit message that nobody else has seen yet.
const PRIVATE_FILE: u32 = 0o600;

/// A value that lives in a file.
///
/// A change takes effect in this process at once. [`Stored::save`] later applies it to what
/// the file says by then, so that two processes do not undo each other's changes.
pub struct Stored<Value> {
    file: PathBuf,
    state: Mutex<State<Value>>,
    /// Held while the file is written.
    saving: Mutex<()>,
}

struct State<Value> {
    value: Arc<Value>,
    /// The changes that the file does not have yet.
    unsaved: Vec<Change<Value>>,
}

type Change<Value> = Box<dyn Fn(&mut Value) + Send>;

/// A file that could not be read or written.
#[derive(Debug, Display, Error)]
#[display("{}: {reason}", file.display())]
pub struct StoreError {
    pub file: PathBuf,
    #[error(not(source))]
    reason: String,
}

impl StoreError {
    pub(crate) fn new(file: PathBuf, reason: &impl ToString) -> Self {
        Self {
            file,
            reason: reason.to_string(),
        }
    }
}

impl<Value: Clone + Default + DeserializeOwned + Serialize> Stored<Value> {
    /// Read the file. Without one the value is the default, and with a broken one as well, but
    /// then there is an error to show.
    #[must_use]
    pub fn load(file: PathBuf) -> (Self, Option<StoreError>) {
        let (value, error) = match read::<Host, _>(&file) {
            Ok(value) => (value, None),
            Err(error) => (Value::default(), Some(error)),
        };
        let state = State {
            value: Arc::new(value),
            unsaved: Vec::new(),
        };
        let stored = Self {
            file,
            state: Mutex::new(state),
            saving: Mutex::default(),
        };
        (stored, error)
    }

    #[must_use]
    pub fn get(&self) -> Arc<Value> {
        Arc::clone(&self.state().value)
    }

    /// Change the value now, and the file when it is saved. The change may be applied twice.
    pub fn update(&self, change: impl Fn(&mut Value) + Send + 'static) {
        let mut state = self.state();
        change(Arc::make_mut(&mut state.value));
        state.unsaved.push(Box::new(change));
    }

    /// Whether the file has every change, or is being written with the last ones.
    #[must_use]
    pub fn is_saved(&self) -> bool {
        self.state().unsaved.is_empty()
    }

    /// Apply the changes since the last time to the file. A broken file is replaced, and a
    /// copy of it kept beside it, along with the copies of earlier ones.
    ///
    /// This returns after what other threads are saving has been written too, so that the
    /// program can end.
    ///
    /// # Errors
    ///
    /// If the file cannot be written. The changes are lost then, but for this process.
    pub fn save(&self) -> Result<(), StoreError> {
        self.save_on::<Host>()
    }

    fn save_on<Sys>(&self) -> Result<(), StoreError>
    where
        Sys: FsCanonicalize
            + FsCopy
            + FsLock
            + FsOpen
            + FsReadToString
            + FsRemoveFile
            + FsRename
            + FsSyncAll,
    {
        let error = |reason: io::Error| StoreError::new(self.file.clone(), &reason);
        let _saving = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
        let changes = std::mem::take(&mut self.state().unsaved);
        if changes.is_empty() {
            return Ok(());
        }
        if let Some(directory) = self.file.parent() {
            let mut builder = DirBuilder::new();
            builder.recursive(true).mode(PRIVATE_DIRECTORY);
            builder.create(directory).map_err(error)?;
        }
        // Held until the end, so that no other process reads before this one has written.
        let lock = self.file.with_added_extension("lock");
        let lock = Sys::open(private_file().truncate(false), &lock).map_err(error)?;
        Sys::lock(&lock).map_err(error)?;
        let old = read::<Sys, Value>(&self.file);
        let is_broken = old.is_err();
        let mut value = old.unwrap_or_default();
        for change in changes {
            change(&mut value);
        }
        let text = toml::to_string_pretty(&value);
        let text = text.map_err(|reason| StoreError::new(self.file.clone(), &reason))?;
        replace::<Sys>(&self.file, &text, is_broken).map_err(error)
    }

    fn state(&self) -> MutexGuard<'_, State<Value>> {
        // A change that panicked has left a whole value behind, if perhaps an odd one.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn read<Sys, Value>(file: &Path) -> Result<Value, StoreError>
where
    Sys: FsReadToString,
    Value: Default + DeserializeOwned,
{
    match Sys::read_to_string(file) {
        Ok(text) => {
            toml::from_str(&text).map_err(|reason| StoreError::new(file.to_owned(), &reason))
        }
        Err(reason) if reason.kind() == ErrorKind::NotFound => Ok(Value::default()),
        Err(reason) => Err(StoreError::new(file.to_owned(), &reason)),
    }
}

/// Write the file whole or not at all. Of a broken file, a copy is made first.
fn replace<Sys>(file: &Path, text: &str, is_broken: bool) -> io::Result<()>
where
    Sys: FsCanonicalize + FsCopy + FsOpen + FsRemoveFile + FsRename + FsSyncAll,
{
    // A file that is a link, into a repository of dotfiles say, stays one.
    let target = Sys::canonicalize(file).unwrap_or_else(|_| file.to_owned());
    let permissions = target.metadata().map(|metadata| metadata.permissions());
    let temporary = target.with_added_extension("new");
    let replaced = write::<Sys>(&temporary, text, permissions.ok())
        // Not earlier, or each try that fails would leave one more copy behind.
        .and_then(|()| match is_broken {
            true => copy_broken::<Sys>(file),
            false => Ok(()),
        })
        .and_then(|()| Sys::rename(&temporary, &target));
    if replaced.is_err() {
        // What went wrong before says more than a failure to tidy up.
        let _ = Sys::remove_file(&temporary);
    }
    replaced
}

/// Without permissions to take over, the file is for the user alone.
fn write<Sys>(file: &Path, text: &str, permissions: Option<Permissions>) -> io::Result<()>
where
    Sys: FsOpen + FsSyncAll,
{
    let mut output = Sys::open(private_file().truncate(true), file)?;
    if let Some(permissions) = permissions {
        output.set_permissions(permissions)?;
    }
    output.write_all(text.as_bytes())?;
    Sys::sync_all(&output)
}

/// Write to a file, which is for the user alone if it is new.
fn private_file() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).create(true).mode(PRIVATE_FILE);
    options
}

/// Copy a broken file to the first name that no earlier copy has.
fn copy_broken<Sys>(file: &Path) -> io::Result<()>
where
    Sys: FsCopy + FsRemoveFile,
{
    let first = file.with_added_extension("broken");
    let later = (1_u32..).map(|number| first.with_added_extension(number.to_string()));
    let copy = once(first.clone())
        .chain(later)
        .find(|copy| copy.symlink_metadata().is_err())
        .ok_or(ErrorKind::AlreadyExists)?;
    Sys::copy(file, &copy).map(drop).inspect_err(|_| {
        // Half a copy would keep its name from a whole one.
        let _ = Sys::remove_file(&copy);
    })
}

#[cfg(test)]
mod tests;
