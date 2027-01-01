use derive_more::{Display, Error};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// A value that lives in a file.
///
/// A change takes effect in this process at once. [`Stored::save`] later applies it to what
/// the file says by then, so that two processes do not undo each other's changes.
pub struct Stored<Value> {
    file: PathBuf,
    state: Mutex<State<Value>>,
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
    fn new(file: PathBuf, reason: &impl ToString) -> Self {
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
        let (value, error) = match read(&file) {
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

    #[must_use]
    pub fn is_saved(&self) -> bool {
        self.state().unsaved.is_empty()
    }

    /// Apply the changes since the last time to the file. A broken file is replaced, and a
    /// copy of it kept beside it.
    ///
    /// # Errors
    ///
    /// If the file cannot be written. The changes are lost then, but for this process.
    pub fn save(&self) -> Result<(), StoreError> {
        let error = |reason: io::Error| StoreError::new(self.file.clone(), &reason);
        let changes = std::mem::take(&mut self.state().unsaved);
        if changes.is_empty() {
            return Ok(());
        }
        if let Some(directory) = self.file.parent() {
            fs::create_dir_all(directory).map_err(error)?;
        }
        // Held until the end, so that no other process reads before this one has written.
        let lock = File::create(self.file.with_added_extension("lock")).map_err(error)?;
        lock.lock().map_err(error)?;
        let mut value = match read::<Value>(&self.file) {
            Ok(value) => value,
            Err(_) => {
                fs::copy(&self.file, self.file.with_added_extension("broken")).map_err(error)?;
                Value::default()
            }
        };
        for change in changes {
            change(&mut value);
        }
        let text = toml::to_string_pretty(&value);
        let text = text.map_err(|reason| StoreError::new(self.file.clone(), &reason))?;
        replace(&self.file, &text).map_err(error)
    }

    fn state(&self) -> MutexGuard<'_, State<Value>> {
        // A change that panicked has left a whole value behind, if perhaps an odd one.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn read<Value: Default + DeserializeOwned>(file: &Path) -> Result<Value, StoreError> {
    match fs::read_to_string(file) {
        Ok(text) => {
            toml::from_str(&text).map_err(|reason| StoreError::new(file.to_owned(), &reason))
        }
        Err(reason) if reason.kind() == ErrorKind::NotFound => Ok(Value::default()),
        Err(reason) => Err(StoreError::new(file.to_owned(), &reason)),
    }
}

/// Write the file whole or not at all.
fn replace(file: &Path, text: &str) -> io::Result<()> {
    // A file that is a link, into a repository of dotfiles say, stays one.
    let file = fs::canonicalize(file).unwrap_or_else(|_| file.to_owned());
    let temporary = file.with_added_extension("new");
    let mut output = File::create(&temporary)?;
    output.write_all(text.as_bytes())?;
    output.sync_all()?;
    fs::rename(temporary, file)
}

#[cfg(test)]
mod tests;
