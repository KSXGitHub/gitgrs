//! Repositories on the same machine, which are read without starting a program.

use crate::{
    RemoteError, RemoteResult, RemoteUrl, Session, objects::without_replacements,
    session::FailureSlot, transport::Purpose,
};
use gix::{ObjectId, bstr::ByteSlice, sec::Trust, utils::io::pipe};
use gix_transport::{
    Protocol,
    client::{
        blocking_io::Transport,
        git::{ConnectMode, blocking_io::Connection},
    },
};
use receive_pack::ReceivePack;
use std::{
    io::{self, BufRead, BufWriter, Read, Write},
    path::PathBuf,
    thread,
};
use upload_pack::UploadPack;

mod receive_pack;
mod upload_pack;

/// How many writes wait for the other side to take them.
const WAITING_WRITES: usize = 16;

/// Open the repository at a `file://` URL or a path, which is a working directory
/// or a git directory.
pub(crate) fn open(url: &RemoteUrl) -> RemoteResult<gix::Repository> {
    let path = PathBuf::from(url.inner().path.to_os_str_lossy().into_owned());
    gix::open(&path)
        .or_else(|error| {
            // git accepts a path without the suffix of a bare repository.
            let mut with_suffix = path.into_os_string();
            with_suffix.push(".git");
            gix::open(PathBuf::from(with_suffix)).map_err(|_| error)
        })
        .map_err(|_| RemoteError::RepositoryNotFound {
            url: url.to_string(),
        })
}

/// Serve the repository at `url` from another thread, as if it were on another
/// machine.
pub(crate) fn connect(
    repository: &gix::Repository,
    url: &RemoteUrl,
    purpose: &Purpose,
    session: &Session,
    failures: &FailureSlot,
) -> RemoteResult<Box<dyn Transport>> {
    let served = open(&url.seen_from(repository, &session.environment)?)?;
    check_owner(&served, purpose)?;
    let served = served.into_sync();
    let server = match purpose {
        Purpose::Fetch => Server::UploadPack(UploadPack {
            session: session.clone(),
            client_tips: complete_tips(repository)?,
        }),
        Purpose::Push { hooks } => Server::ReceivePack(ReceivePack {
            session: session.clone(),
            hooks: hooks.clone(),
        }),
    };
    let version = match purpose {
        Purpose::Fetch => Protocol::V2,
        Purpose::Push { .. } => Protocol::V0,
    };
    let (request_writer, request_reader) = pipe::unidirectional(WAITING_WRITES);
    let (response_writer, response_reader) = pipe::unidirectional(WAITING_WRITES);
    let server_failures = failures.clone();
    thread::Builder::new()
        .name("gitgrs-remote-local".to_owned())
        .spawn(move || {
            let mut input = Arrived(request_reader);
            let mut output = BufWriter::new(response_writer);
            let served = without_replacements(&served.to_thread_local());
            if let Err(error) = server.serve(served, &mut input, &mut output) {
                // The client asks for the reason once it sees the connection end,
                // which is when this thread drops the input and the output.
                server_failures.record(error);
            }
        })
        .map_err(|source| RemoteError::Connection {
            address: url.to_string(),
            source,
        })?;
    let connection = Connection::new(
        response_reader,
        request_writer,
        version,
        url.inner().path.clone(),
        None::<(String, Option<u16>)>,
        ConnectMode::Process,
        false,
    )
    .custom_url(Some(url.inner().to_bstring()));
    Ok(Box::new(connection))
}

/// Fail for a push into a repository of somebody else, whose hooks would run with
/// the rights of this user.
fn check_owner(served: &gix::Repository, purpose: &Purpose) -> RemoteResult<()> {
    match (purpose, served.git_dir_trust()) {
        (Purpose::Fetch, _) | (Purpose::Push { .. }, Trust::Full) => Ok(()),
        (Purpose::Push { .. }, Trust::Reduced) => Err(RemoteError::ForeignRepository {
            path: served.git_dir().to_owned(),
        }),
    }
}

/// Returns what has arrived. The pipe itself waits until the buffer that it is
/// given is full, which never happens at the end of a pack.
struct Arrived(pipe::Reader);

impl Read for Arrived {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut arrived = self.0.fill_buf()?;
        let count = arrived.read(buffer)?;
        self.0.consume(count);
        Ok(count)
    }
}

enum Server {
    UploadPack(UploadPack),
    ReceivePack(ReceivePack),
}

impl Server {
    /// Answer until the client closes the connection.
    fn serve(
        &self,
        repository: gix::Repository,
        input: &mut impl Read,
        output: &mut impl Write,
    ) -> RemoteResult<()> {
        match self {
            Self::UploadPack(server) => server.serve(&repository, input, output),
            Self::ReceivePack(server) => server.serve(repository, input, output),
        }
    }
}

/// What the refs of a repository point at, if it has everything that they need.
fn complete_tips(repository: &gix::Repository) -> RemoteResult<Vec<ObjectId>> {
    if repository.is_shallow()? {
        return Ok(Vec::new());
    }
    tips(repository)
}

/// What the refs of a repository point at.
pub(crate) fn tips(repository: &gix::Repository) -> RemoteResult<Vec<ObjectId>> {
    let mut tips = Vec::new();
    for reference in repository.references()?.all()? {
        if let Some(id) = reference?.try_id() {
            tips.push(id.detach());
        }
    }
    Ok(tips)
}

#[cfg(test)]
mod tests;
