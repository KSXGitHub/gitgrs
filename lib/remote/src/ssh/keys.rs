use super::{key_cipher::is_supported, target::Target};
use bstr::ByteSlice;
use russh::keys::{
    PrivateKey, PublicKey,
    agent::{AgentIdentity, client::AgentClient},
    decode_secret_key, load_public_key,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::net::UnixStream;
use zeroize::Zeroizing;

pub(super) type Agent = AgentClient<UnixStream>;

/// A key that the user may be known by.
pub(super) enum Identity {
    Agent(Box<AgentIdentity>),
    File(KeyFile),
}

pub(super) struct KeyFile {
    pub path: PathBuf,
    /// The public half, if it can be read without the passphrase.
    pub public: Option<PublicKey>,
    pub private: PrivateHalf,
}

pub(super) enum PrivateHalf {
    Plain(Arc<PrivateKey>),
    /// The text of the file.
    Encrypted(Zeroizing<String>),
    /// Encrypted in a way that the library does not know.
    Unsupported,
}

impl KeyFile {
    /// Read a file. Nothing if it has no private key that can be used.
    fn read(path: PathBuf) -> Option<Self> {
        let text = fs::read(&path).ok()?;
        let text = Zeroizing::new(text.to_str().ok()?.to_owned());
        if let Ok(key) = decode_secret_key(&text, None) {
            return Some(Self {
                path,
                public: Some(key.public_key().clone()),
                private: PrivateHalf::Plain(Arc::new(key)),
            });
        }
        let own_public = PrivateKey::from_openssh(text.as_bytes())
            .ok()
            .filter(PrivateKey::is_encrypted)
            .map(|key| key.public_key().clone());
        if own_public.is_none() && !text.contains("ENCRYPTED") {
            return None;
        }
        Some(Self {
            public: own_public.or_else(|| load_public_key(public_path(&path)).ok()),
            path,
            private: if is_supported(&text) {
                PrivateHalf::Encrypted(text)
            } else {
                PrivateHalf::Unsupported
            },
        })
    }
}

/// Where the public half of a private key is.
fn public_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".pub");
    name.into()
}

/// The identities of the user in the order to try them: what the agent holds,
/// starting with the configured ones, and then the files that it does not hold.
pub(super) fn identities(target: &Target, held: Vec<AgentIdentity>) -> Vec<Identity> {
    let paths = target.identity_files();
    let configured = paths
        .iter()
        .flat_map(|path| [public_path(path), path.clone()])
        .map(load_public_key)
        .filter_map(Result::ok);
    let files = paths
        .iter()
        .cloned()
        .filter_map(KeyFile::read)
        .collect::<Vec<_>>();
    let configured = configured
        .chain(files.iter().filter_map(|file| file.public.clone()))
        .collect::<Vec<_>>();
    let is_configured = |identity: &AgentIdentity| {
        let held = identity.public_key();
        configured
            .iter()
            .any(|key| key.key_data() == held.key_data())
    };
    let (mut first, others) = held.into_iter().partition::<Vec<_>, _>(is_configured);
    if !target.uses_identity_files_only() {
        first.extend(others);
    }
    let is_held = |file: &KeyFile| {
        file.public.as_ref().is_some_and(|key| {
            first
                .iter()
                .any(|held| held.public_key().key_data() == key.key_data())
        })
    };
    let files = files
        .into_iter()
        .filter(|file| !is_held(file))
        .collect::<Vec<_>>();
    let held = first.into_iter().map(Box::new).map(Identity::Agent);
    held.chain(files.into_iter().map(Identity::File)).collect()
}
