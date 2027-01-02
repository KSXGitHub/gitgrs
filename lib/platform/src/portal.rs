//! The desktop portal, which opens links and files and tells what the desktop is set to.
//! <https://flatpak.github.io/xdg-desktop-portal/docs/>

pub(crate) use settings::SettingsWatch;

use crate::{
    dbus::{Body, Call, Connection, Kind, Message, Signal, Value, Wait},
    options::Environment,
};
use derive_more::{Display, Error, From};
use std::{
    fs::File,
    io,
    os::fd::{AsFd, BorrowedFd},
    path::Path,
    time::{Duration, Instant},
};

mod settings;

#[cfg(test)]
mod tests;

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";

/// How long a portal may take to start and to answer a call.
const CALL_PATIENCE: Duration = Duration::from_secs(25);

/// How long the user may take to choose a program.
const USER_PATIENCE: Duration = Duration::from_secs(600);

/// Names the request in the path of the object that its outcome comes from.
const REQUEST_TOKEN: &str = "gitgrs";

/// Why the desktop did not open something.
#[derive(Debug, Display, Error, From)]
#[non_exhaustive]
pub enum PortalError {
    #[display("The desktop has no service that opens links and files (xdg-desktop-portal).")]
    NoPortal,
    #[display("The desktop could not open it.")]
    Failed,
    #[display("The desktop refused to open it: {_0}")]
    #[from(skip)]
    #[error(ignore)]
    Refused(String),
    #[display("Cannot read the file: {_0}")]
    #[from(skip)]
    Unreadable(io::Error),
    #[display("Cannot talk to the desktop: {_0}")]
    Bus(io::Error),
}

/// Opens things with the programs that the user chose for them.
///
/// Every call waits for the desktop, which may ask the user first. So a window makes
/// them on another thread.
#[derive(Clone, Debug)]
pub struct Portal {
    /// Where the session bus is. `None` outside a session.
    bus: Option<String>,
    /// The window that a question to the user belongs to, as `WindowSystem::portal_name`
    /// has it.
    parent: String,
}

impl Portal {
    #[must_use]
    pub fn new(environment: &Environment) -> Self {
        Self {
            bus: environment.session_bus.clone(),
            parent: String::new(),
        }
    }

    #[must_use]
    pub(crate) fn for_window(mut self, window: String) -> Self {
        self.parent = window;
        self
    }

    /// Open a link, such as a web page.
    pub fn open_uri(&self, uri: &str) -> Result<(), PortalError> {
        self.open("OpenURI", Body::new().text(&self.parent).text(uri), &[])
    }

    /// Open a file with the program for its type, or a directory with the file manager.
    pub fn open_file(&self, path: &Path) -> Result<(), PortalError> {
        self.open_path("OpenFile", path)
    }

    /// Show a file or a directory among the others of the directory that holds it.
    pub fn open_directory(&self, path: &Path) -> Result<(), PortalError> {
        self.open_path("OpenDirectory", path)
    }

    fn open_path(&self, member: &str, path: &Path) -> Result<(), PortalError> {
        let file = open_existing(path).map_err(PortalError::Unreadable)?;
        let body = Body::new().text(&self.parent).file();
        self.open(member, body, &[file.as_fd()])
    }

    fn open(&self, member: &str, body: Body, files: &[BorrowedFd<'_>]) -> Result<(), PortalError> {
        let bus = self.bus.as_deref().ok_or(PortalError::NoPortal)?;
        let wait = patience(CALL_PATIENCE);
        let mut connection = Connection::open(bus, wait)?;
        let request = request_path(connection.name());
        let rule = format!("type='signal',sender='{DESTINATION}',path='{request}'");
        connection.subscribe(&rule, wait)?;
        let call = Call {
            destination: DESTINATION,
            path: OBJECT,
            interface: "org.freedesktop.portal.OpenURI",
            member,
        };
        let body = body.options(&[("handle_token", REQUEST_TOKEN)]);
        let reply = connection.call(call, &body, files, wait)?;
        let response = Signal {
            sender: &reply.sender,
            path: &handle(&reply)?,
            interface: "org.freedesktop.portal.Request",
            member: "Response",
        };
        // The portal gives a request up when the connection that made it closes.
        let wait = patience(USER_PATIENCE);
        loop {
            let signal = connection.next_signal(wait)?;
            if signal.is_signal(response) {
                return outcome(&signal);
            }
        }
    }
}

fn patience(duration: Duration) -> Wait<'static> {
    Wait {
        deadline: Instant::now().checked_add(duration),
        stop: None,
    }
}

/// Open a file or a directory, and nothing that would wait for a writer.
fn open_existing(path: &Path) -> io::Result<File> {
    let kind = path.metadata()?.file_type();
    match kind.is_file() || kind.is_dir() {
        true => File::open(path),
        false => Err(io::ErrorKind::InvalidInput.into()),
    }
}

/// The object that the outcome of a request comes from.
fn request_path(connection: &str) -> String {
    let sender = connection.trim_start_matches(':').replace('.', "_");
    format!("{OBJECT}/request/{sender}/{REQUEST_TOKEN}")
}

/// Read the answer to the call, which says where the outcome will come from.
fn handle(reply: &Message) -> Result<String, PortalError> {
    match (reply.kind, reply.values.first().and_then(Value::as_text)) {
        (Kind::Return, Some(handle)) => Ok(handle.to_owned()),
        (Kind::Error, _) if is_absence(&reply.error_name) => Err(PortalError::NoPortal),
        (Kind::Error, Some(reason)) => Err(PortalError::Refused(reason.to_owned())),
        _ => Err(PortalError::Failed),
    }
}

/// Whether an error says that there is no portal, or one that does not open things.
fn is_absence(error_name: &str) -> bool {
    [
        "org.freedesktop.DBus.Error.ServiceUnknown",
        "org.freedesktop.DBus.Error.NameHasNoOwner",
        "org.freedesktop.DBus.Error.UnknownInterface",
        "org.freedesktop.DBus.Error.UnknownMethod",
    ]
    .contains(&error_name)
}

/// The user who closes the question has changed their mind, which is no error.
fn outcome(response: &Message) -> Result<(), PortalError> {
    match response.values.first() {
        Some(Value::U32(0 | 1)) => Ok(()),
        _ => Err(PortalError::Failed),
    }
}
