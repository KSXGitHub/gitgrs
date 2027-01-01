use derive_more::{Display, Error, From};
use std::path::PathBuf;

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
        source: std::io::Error,
    },
    #[display("this is a bare repository, which has no working directory")]
    Bare,
    #[display("cancelled")]
    Cancelled,
}

pub type GitResult<Value> = Result<Value, GitError>;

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
