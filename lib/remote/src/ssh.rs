use crate::{
    RemoteError, RemoteResult, RemoteUrl, Session,
    session::FailureSlot,
    socket::{Address, SILENCE_LIMIT, Socket, connection_error},
};
use bstr::BString;
use gix::url::expand_path;
use gix_transport::{
    Protocol, Service,
    client::{
        blocking_io::Transport,
        git::{ConnectMode, blocking_io::Connection as GitConnection},
    },
};
use host_key::HostKeyCheck;
use login::{Connection, Login};
use program::{Half, Place, Program};
use runner::Runner;
use russh::{
    SshId,
    client::{Config, connect_stream},
    kex,
};
use std::{collections::VecDeque, io, sync::Arc};
use target::Target;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
};

mod config;
mod host_key;
mod keys;
mod known_hosts;
mod login;
mod pattern;
mod program;
mod runner;
mod target;

/// What this program calls itself when it greets a server.
const CLIENT: &str = concat!("SSH-2.0-gitgrs_", env!("CARGO_PKG_VERSION"));

/// The most servers that a connection goes through.
const MOST_SERVERS: usize = 8;

/// The ways to agree on a key, starting with the preferred one. The last ones
/// are for servers that are limited to older algorithms.
const KEY_EXCHANGES: &[kex::Name] = &[
    kex::MLKEM768X25519_SHA256,
    kex::CURVE25519,
    kex::CURVE25519_PRE_RFC_8731,
    kex::ECDH_SHA2_NISTP256,
    kex::ECDH_SHA2_NISTP384,
    kex::ECDH_SHA2_NISTP521,
    kex::DH_G16_SHA512,
    kex::DH_GEX_SHA256,
    kex::DH_G14_SHA256,
    kex::EXTENSION_SUPPORT_AS_CLIENT,
    kex::EXTENSION_OPENSSH_STRICT_KEX_AS_CLIENT,
];

/// Run the program of `service` on an SSH server.
pub(crate) fn connect(
    url: &RemoteUrl,
    service: Service,
    session: &Session,
    failures: &FailureSlot,
) -> RemoteResult<Box<dyn Transport>> {
    let path = expand_path::for_shell(url.inner().path.clone());
    let command = command(service, &path).ok_or_else(|| RemoteError::InvalidUrl {
        url: url.to_string(),
        reason: "the path starts with a dash".to_owned(),
    })?;
    let runner = Runner::new(&session.cancel)?;
    let target = Target::new(url.clone(), &session.environment)?;
    let place = Place {
        address: target.address.clone(),
        url: url.clone(),
        failures: failures.clone(),
    };
    let connections = log_in(&runner, session, target)?;
    let (version, variables): (_, &[_]) = match service {
        Service::UploadPack => (Protocol::V2, &[("GIT_PROTOCOL", "version=2")]),
        Service::ReceivePack => (Protocol::V0, &[]),
    };
    let program = Program::start(runner, connections, place, &command, variables)?;
    let half = Half::new(program);
    let connection = GitConnection::new(
        half.clone(),
        half,
        version,
        path,
        None::<(String, Option<u16>)>,
        ConnectMode::Process,
        false,
    );
    // The library would take the path alone for the URL.
    let url = url.without_password();
    Ok(Box::new(connection.custom_url(Some(url))))
}

/// The command as a shell on the server reads it. Nothing if git would take the
/// path for an option.
fn command(service: Service, path: &BString) -> Option<Vec<u8>> {
    if path.starts_with(b"-") {
        return None;
    }
    let mut command = format!("{} '", service.as_str()).into_bytes();
    for &byte in path.iter() {
        match byte {
            b'\'' => command.extend_from_slice(br"'\''"),
            // A C shell replaces it even within quotes.
            b'!' => command.extend_from_slice(br"'\!'"),
            byte => command.push(byte),
        }
    }
    command.push(b'\'');
    Some(command)
}

/// Connect to the target, through other servers if the configuration says so.
/// Each connection runs inside of the one before it.
fn log_in(runner: &Runner, session: &Session, target: Target) -> RemoteResult<Vec<Connection>> {
    let mut connections = Vec::<Connection>::new();
    for target in route(target)? {
        let connection = match connections.last() {
            None => {
                let socket = Socket::connect(&target.address, &session.cancel)?;
                let stream = into_async(runner, socket)
                    .map_err(|source| connection_error(&target.address, source))?;
                start(runner, session, &target, stream)
            }
            Some(previous) => {
                let Address { host, port } = target.address.clone();
                let channel = runner
                    .wait(&target.address.to_string(), SILENCE_LIMIT, async {
                        previous
                            .channel_open_direct_tcpip(host, port.into(), "127.0.0.1", 0)
                            .await
                    })?
                    .map_err(|error| host_key::library_error(&target.address, error))?;
                start(runner, session, &target, channel.into_stream())
            }
        }?;
        connections.push(Login::new(runner, session, &target, connection).run()?);
    }
    Ok(connections)
}

/// The target and the servers on the way to it, starting with the first one to
/// connect to.
fn route(target: Target) -> RemoteResult<VecDeque<Target>> {
    let mut route = VecDeque::from([target]);
    loop {
        let jumps = route.front().map(Target::jumps).transpose()?;
        let jumps = jumps.unwrap_or_default();
        if jumps.is_empty() {
            return Ok(route);
        }
        for jump in jumps.into_iter().rev() {
            route.push_front(jump);
        }
        if route.len() > MOST_SERVERS {
            return Err(RemoteError::Ssh {
                reason: "the ProxyJump settings lead through too many servers".to_owned(),
            });
        }
    }
}

fn into_async(runner: &Runner, socket: Socket) -> io::Result<TcpStream> {
    let stream = socket.into_stream();
    stream.set_nonblocking(true)?;
    let _guard = runner.enter();
    TcpStream::from_std(stream)
}

fn start(
    runner: &Runner,
    session: &Session,
    target: &Target,
    stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static,
) -> RemoteResult<Connection> {
    let check = HostKeyCheck::of(target, &session.credentials)?;
    let mut config = Config::default();
    config.client_id = SshId::Standard(CLIENT.into());
    config.preferred.kex = KEY_EXCHANGES.into();
    config.preferred.key = check.kinds(&config.preferred.key).into();
    runner
        .wait(
            &target.address.to_string(),
            SILENCE_LIMIT,
            connect_stream(Arc::new(config), stream, check),
        )?
        .map_err(|failure| failure.explain(&target.address))
}
