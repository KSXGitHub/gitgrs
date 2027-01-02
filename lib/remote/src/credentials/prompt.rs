use super::{Credential, Secret};
use crate::RemoteUrl;
use std::path::PathBuf;

/// How a connection asks the user.
///
/// Every function is called on the thread of the operation and may take as long
/// as the user does. Nothing as an answer means that the user gave up.
pub trait Prompt: Send + Sync {
    fn user_password(&self, request: &PasswordRequest) -> Option<PasswordAnswer>;
    fn passphrase(&self, request: &PassphraseRequest) -> Option<Secret>;
    fn trust_host(&self, request: &HostKeyRequest) -> HostDecision;
}

/// A server that needs a password.
#[derive(Clone, Debug)]
pub struct PasswordRequest {
    pub url: RemoteUrl,
    /// The user name that the server refused, or else the one that the URL or the
    /// configuration says. An SSH connection keeps to this one whatever the answer
    /// says.
    pub user: Option<String>,
    /// What an SSH server asks for, if it says so in its own words.
    pub question: Option<String>,
    /// Why the password that was given before is not enough, if there was one.
    pub refusal: Option<PasswordRefusal>,
    /// Whether the credential helpers that git is configured with get a password that is
    /// [remembered](PasswordAnswer::is_remembered). They may keep it for good.
    pub has_helper: bool,
}

/// What a server has against a password.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PasswordRefusal {
    /// It is not the password of the user.
    Wrong,
    /// The server knows it, and does not allow with it what was asked for.
    NotAllowed,
}

/// What the user gave for a server.
#[derive(Clone, Debug)]
pub struct PasswordAnswer {
    pub credential: Credential,
    /// Whether a password that the server accepts is kept until the program ends,
    /// and for an HTTP server also in the credential helpers that git is configured
    /// with. Otherwise it is for this operation alone.
    ///
    /// The answer to a [`PasswordRequest::question`] is not kept either way.
    pub is_remembered: bool,
}

/// A private key that is encrypted.
#[derive(Clone, Debug)]
pub struct PassphraseRequest {
    pub key_file: PathBuf,
    /// Whether an earlier passphrase did not decrypt the key.
    pub refused: bool,
}

/// An SSH server whose key is in no `known_hosts` file.
#[derive(Clone, Debug)]
pub struct HostKeyRequest {
    pub host: String,
    pub port: u16,
    /// The kind of the key, such as `ssh-ed25519`.
    pub algorithm: String,
    /// The fingerprint as OpenSSH shows it, such as `SHA256:…`.
    pub fingerprint: String,
    /// Whether a key of another kind is known for this server. That is either a
    /// new key of the server or another server in its place.
    pub has_other_key: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostDecision {
    /// Connect, and add the key to the `known_hosts` file.
    TrustAlways,
    /// Connect this time alone.
    TrustOnce,
    Refuse,
}

/// A prompt that gives up every time, for an operation that nobody watches.
#[derive(Clone, Copy, Debug)]
pub struct NoPrompt;

impl Prompt for NoPrompt {
    fn user_password(&self, _: &PasswordRequest) -> Option<PasswordAnswer> {
        None
    }

    fn passphrase(&self, _: &PassphraseRequest) -> Option<Secret> {
        None
    }

    fn trust_host(&self, _: &HostKeyRequest) -> HostDecision {
        HostDecision::Refuse
    }
}
