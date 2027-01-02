use crate::UnsupportedFormat;
use derive_more::{Display, Error, From};
use std::{io, path::PathBuf};

/// Why reading a repository failed.
#[derive(Debug, Display, Error, From)]
#[non_exhaustive]
pub enum GitError {
    #[display("{}", describe(_0))]
    Library(#[error(source)] gix::Error),
    #[display("{}: {source}", path.display())]
    #[from(ignore)]
    File {
        path: PathBuf,
        source: io::Error,
    },
    #[display("{} is not a regular file", _0.display())]
    #[error(ignore)]
    #[from(ignore)]
    Irregular(PathBuf),
    #[display("this is a bare repository, which has no working directory")]
    Bare,
    #[display("there is no repository at {} any more", git_dir.display())]
    #[from(ignore)]
    Gone {
        git_dir: PathBuf,
    },
    Format(UnsupportedFormat),
    #[display("cancelled")]
    Cancelled,
}

pub type GitResult<Value> = Result<Value, GitError>;

/// What the system said, if that is the cause.
pub(crate) fn system_error(error: &gix::Error) -> Option<io::Error> {
    let cause = error.downcast_any_ref::<io::Error>()?;
    Some(match cause.raw_os_error() {
        Some(code) => io::Error::from_raw_os_error(code),
        None => cause.kind().into(),
    })
}

/// The error and its causes on one line, without the source locations that the
/// library appends to its own rendering and the classes that it marks an error with.
fn describe(error: &gix::Error) -> String {
    let classes = error.classify().map(|found| found.class());
    let classes: Vec<_> = classes.map(|class| format!("{class:?}")).collect();
    let mut text = error.to_string();
    let mut cause = std::error::Error::source(error);
    while let Some(next) = cause {
        let message = next.to_string();
        if !text.contains(&message) && !classes.contains(&message) {
            text.push_str(": ");
            text.push_str(&message);
        }
        cause = next.source();
    }
    text
}

#[cfg(test)]
mod tests;
