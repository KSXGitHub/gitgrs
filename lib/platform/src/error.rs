use derive_more::{Display, Error, From};
use std::{io, path::PathBuf};
use x11rb::errors::{ConnectError, ConnectionError, ReplyError, ReplyOrIdError};

/// Why a window cannot be shown, or stopped being shown.
#[derive(Debug, Display, Error, From)]
#[non_exhaustive]
pub enum PlatformError {
    #[display(
        "There is no display to show a window on. Neither the WAYLAND_DISPLAY variable nor the \
         DISPLAY variable is set, which is so outside a graphical session."
    )]
    NoDisplay,
    #[display("Cannot connect to the display {display}: {source}")]
    #[from(skip)]
    Connect {
        display: String,
        source: Box<ConnectError>,
    },
    #[display("Cannot connect to the Wayland compositor at {}: {source}", socket.display())]
    #[from(skip)]
    ConnectWayland { socket: PathBuf, source: io::Error },
    #[display("The Wayland compositor does not offer {_0}, which a window needs.")]
    #[error(ignore)]
    #[from(skip)]
    MissingProtocol(&'static str),
    #[display("The Wayland compositor does not answer.")]
    WaylandSilent,
    #[display("The connection to the Wayland compositor was lost: {_0}")]
    #[from(skip)]
    WaylandLost(io::Error),
    /// One side of the connection did not keep to the protocol.
    #[display("The connection to the Wayland compositor ended over {interface}: {reason}")]
    #[from(skip)]
    WaylandRefused { interface: String, reason: String },
    #[display("The display does not offer windows with 24-bit colour.")]
    UnsupportedVisual,
    #[display("The connection to the display was lost: {_0}")]
    Connection(ConnectionError),
    #[display("The display refused a request: {_0}")]
    Refused(ReplyError),
    #[display("The display ran out of identifiers.")]
    #[from(skip)]
    IdentifiersExhausted,
    #[display("The window cannot wait for events: {_0}")]
    Wait(io::Error),
}

impl From<ReplyOrIdError> for PlatformError {
    fn from(error: ReplyOrIdError) -> Self {
        match error {
            ReplyOrIdError::IdsExhausted => Self::IdentifiersExhausted,
            ReplyOrIdError::ConnectionError(error) => Self::Connection(error),
            ReplyOrIdError::X11Error(error) => Self::Refused(ReplyError::X11Error(error)),
        }
    }
}
