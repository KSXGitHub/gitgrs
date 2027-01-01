use derive_more::{Display, Error};
use std::io;

/// Why a command did not run to its end.
#[derive(Debug, Display, Error)]
#[non_exhaustive]
pub enum ActionError {
    #[display("cancelled")]
    Cancelled,
    #[display("there is no command")]
    Empty,
    #[display("it asks for something on a terminal, and has none here")]
    AskedOnTerminal,
    #[display("{program} could not be started: {source}")]
    Unstartable { program: String, source: io::Error },
    /// A branch of somebody else can be called `--upload-pack=x`.
    #[display("“{_0}” starts with a dash, so that the command would take it for an option")]
    #[error(ignore)]
    TakenForOption(String),
    /// A branch of somebody else can be called `a;rm${IFS}x`.
    #[display(
        "“{_0}” has characters that a shell could take for a command, and only git is safe from that"
    )]
    #[error(ignore)]
    TakenForCommand(String),
}
