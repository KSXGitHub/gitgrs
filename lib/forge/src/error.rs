use derive_more::{Display, Error, From};
use std::time::Duration;

/// Why a forge did not say whose account it is.
#[derive(Debug, Display, Error, From)]
#[non_exhaustive]
pub enum AskError {
    #[display("The server could not be reached: {_0}")]
    Connection(ureq::Error),
    /// The limit of requests is reached.
    #[display("The server takes no more questions for now. {}", patience(*wait))]
    Limited {
        /// For how long, if the server says so.
        wait: Option<Duration>,
    },
    #[display("The server answers only to people who sign in, which gitgrs does not do here.")]
    SignInRequired,
    #[display("The server answered with the status {_0}.")]
    #[error(ignore)]
    #[from(ignore)]
    Status(u16),
    #[display("The server sent gitgrs on to another one, which it does not ask.")]
    SentElsewhere,
    #[display("The server gave an answer that gitgrs does not understand.")]
    Unintelligible,
    #[display("gitgrs does not know how to ask this server.")]
    UnknownKind,
    #[display("cancelled")]
    Cancelled,
}

fn patience(wait: Option<Duration>) -> String {
    let Some(wait) = wait else {
        return "Try again later.".to_owned();
    };
    match wait.as_secs().div_ceil(60) {
        0 | 1 => "Try again in a minute.".to_owned(),
        minutes => format!("Try again in {minutes} minutes."),
    }
}

#[cfg(test)]
mod tests;
