use super::{
    known_hosts::{self, KnownKeys, Verdict},
    target::{Target, UnknownHost},
};
use crate::{
    Credentials, HostDecision, HostKeyRequest, RemoteError, RemoteResult, socket::Address,
};
use russh::{
    client::Handler,
    keys::{Algorithm, HashAlg, PublicKey, PublicKeyOrCertificate},
};
use std::path::PathBuf;

/// Decides whether the key that a server shows is the right one.
///
/// A key that differs from the known one is always refused.
/// `StrictHostKeyChecking` is about unknown servers alone.
pub(super) struct HostKeyCheck {
    address: Address,
    name: String,
    known: KnownKeys,
    unknown_host: UnknownHost,
    /// Where a new key goes, and whether the name of the server is hashed there.
    register: Option<(PathBuf, bool)>,
    credentials: Credentials,
}

impl HostKeyCheck {
    pub(super) fn of(target: &Target, credentials: &Credentials) -> RemoteResult<Self> {
        let files = target.known_hosts_files();
        let name = target.known_as();
        Ok(Self {
            known: KnownKeys::read(&files, &name)?,
            name,
            address: target.address.clone(),
            unknown_host: target.unknown_host(),
            register: files
                .into_iter()
                .next()
                .map(|file| (file, target.hashes_known_hosts())),
            credentials: credentials.clone(),
        })
    }

    /// The kinds of keys to ask for, starting with those that are known.
    pub(super) fn kinds(&self, supported: &[Algorithm]) -> Vec<Algorithm> {
        let (known, unknown) = supported
            .iter()
            // The signature of this one is made with SHA-1.
            .filter(|algorithm| **algorithm != Algorithm::Rsa { hash: None })
            .cloned()
            .partition::<Vec<_>, _>(|algorithm| self.known.has_kind(algorithm));
        [known, unknown].concat()
    }

    fn check(&self, key: &PublicKey) -> RemoteResult<()> {
        let host = self.name.clone();
        match self.known.judge(key) {
            Verdict::Known => Ok(()),
            Verdict::Changed(position) => Err(RemoteError::HostKeyChanged {
                host,
                file: position.file,
                line: position.line,
            }),
            Verdict::Revoked(position) => Err(RemoteError::HostKeyRevoked {
                host,
                file: position.file,
                line: position.line,
            }),
            Verdict::Unknown { has_other_key } => match self.unknown_host {
                UnknownHost::Accept => {
                    // `ssh` connects even if the key cannot be stored. As an error, this
                    // would leave no way to connect, since nobody is asked.
                    let _ = self.add(key);
                    Ok(())
                }
                UnknownHost::Refuse => Err(RemoteError::HostKeyRefused { host }),
                UnknownHost::Ask => self.ask(key, has_other_key),
            },
        }
    }

    fn ask(&self, key: &PublicKey, has_other_key: bool) -> RemoteResult<()> {
        let request = HostKeyRequest {
            host: self.address.host.clone(),
            port: self.address.port,
            algorithm: key.algorithm().to_string(),
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
            has_other_key,
        };
        match self.credentials.prompt().trust_host(&request) {
            HostDecision::TrustAlways => self.add(key),
            HostDecision::TrustOnce => Ok(()),
            HostDecision::Refuse => Err(RemoteError::HostKeyRefused {
                host: self.name.clone(),
            }),
        }
    }

    fn add(&self, key: &PublicKey) -> RemoteResult<()> {
        match &self.register {
            Some((file, hashed)) => known_hosts::append(file, &self.name, key, *hashed),
            None => Ok(()),
        }
    }
}

impl Handler for HostKeyCheck {
    type Error = ConnectionFailure;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        self.check(&key.public_key())
            .map(|()| true)
            .map_err(ConnectionFailure::Refused)
    }
}

/// Why there is no connection.
#[derive(Debug)]
pub(super) enum ConnectionFailure {
    Library(russh::Error),
    Refused(RemoteError),
}

impl From<russh::Error> for ConnectionFailure {
    fn from(error: russh::Error) -> Self {
        Self::Library(error)
    }
}

impl ConnectionFailure {
    pub(super) fn explain(self, address: &Address) -> RemoteError {
        match self {
            Self::Refused(error) => error,
            Self::Library(error) => library_error(address, error),
        }
    }
}

pub(super) fn library_error(address: &Address, error: russh::Error) -> RemoteError {
    match error {
        russh::Error::IO(source) => RemoteError::Connection {
            address: address.to_string(),
            source,
        },
        russh::Error::Disconnect | russh::Error::HUP => RemoteError::Ssh {
            reason: format!("{address} closed the connection"),
        },
        error => RemoteError::Ssh {
            reason: error.to_string(),
        },
    }
}
