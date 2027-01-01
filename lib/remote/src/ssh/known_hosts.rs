use super::pattern::PatternList;
use crate::{RemoteError, RemoteResult};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use ring::{
    hmac,
    rand::{SecureRandom, SystemRandom},
};
use russh::keys::{Algorithm, PublicKey};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read, Seek, SeekFrom, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

/// What the `known_hosts` files say about the key of a server.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Verdict {
    Known,
    Unknown {
        /// Whether the files have a key of another kind for the server.
        has_other_key: bool,
    },
    /// The files have another key of the same kind for the server.
    Changed(Position),
    Revoked(Position),
}

/// A line of a file, counted from 1.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Position {
    pub file: PathBuf,
    pub line: usize,
}

/// The entries of the `known_hosts` files that are about one server.
#[derive(Debug, Default)]
pub(super) struct KnownKeys(Vec<KnownKey>);

#[derive(Debug)]
struct KnownKey {
    key: PublicKey,
    is_revoked: bool,
    position: Position,
}

impl KnownKeys {
    /// Collect the entries about the server that the files call `name`. A file
    /// that does not exist has none.
    pub(super) fn read(files: &[PathBuf], name: &str) -> RemoteResult<Self> {
        let mut keys = Vec::new();
        for file in files {
            let text = match fs::read(file) {
                Ok(text) => text,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(source) => return Err(file_error(file.to_path_buf(), source)),
            };
            let text = String::from_utf8_lossy(&text);
            let entries = (1_usize..).zip(text.lines());
            keys.extend(entries.filter_map(|(line, text)| {
                let entry = parse_entry(text).filter(|entry| entry.hosts.matches(name))?;
                Some(KnownKey {
                    key: entry.key,
                    is_revoked: entry.is_revoked,
                    position: Position {
                        file: file.clone(),
                        line,
                    },
                })
            }));
        }
        Ok(Self(keys))
    }

    pub(super) fn judge(&self, key: &PublicKey) -> Verdict {
        let same_key = |known: &&KnownKey| known.key.key_data() == key.key_data();
        if let Some(revoked) = self
            .0
            .iter()
            .filter(same_key)
            .find(|known| known.is_revoked)
        {
            return Verdict::Revoked(revoked.position.clone());
        }
        if self.0.iter().any(|known| same_key(&known)) {
            return Verdict::Known;
        }
        let mut trusted = self.0.iter().filter(|known| !known.is_revoked);
        let same_kind = trusted
            .clone()
            .find(|known| known.key.algorithm() == key.algorithm());
        match same_kind {
            Some(other) => Verdict::Changed(other.position.clone()),
            None => Verdict::Unknown {
                has_other_key: trusted.next().is_some(),
            },
        }
    }

    /// Whether a key of this kind is known. A server that has keys of several
    /// kinds should show one of these.
    pub(super) fn has_kind(&self, algorithm: &Algorithm) -> bool {
        let is_rsa = |algorithm: &Algorithm| matches!(algorithm, Algorithm::Rsa { .. });
        self.0.iter().any(|known| {
            let known = known.key.algorithm();
            known == *algorithm || is_rsa(&known) && is_rsa(algorithm)
        })
    }
}

/// Add a key to a `known_hosts` file, which is created if it does not exist.
pub(super) fn append(file: &Path, name: &str, key: &PublicKey, hashed: bool) -> RemoteResult<()> {
    let name = if hashed {
        hash_name(name)?
    } else {
        name.to_ascii_lowercase()
    };
    let key = key.to_openssh().map_err(|error| RemoteError::Ssh {
        reason: error.to_string(),
    })?;
    // The comment of a key that the server sent is empty.
    let line = format!("{name} {}\n", key.trim_end());
    append_line(file, &line).map_err(|source| file_error(file.to_path_buf(), source))
}

fn append_line(file: &Path, line: &str) -> io::Result<()> {
    if let Some(directory) = file.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .mode(0o600)
        .open(file)?;
    if !ends_with_newline(&mut file)? {
        file.write_all(b"\n")?;
    }
    file.write_all(line.as_bytes())
}

fn ends_with_newline(file: &mut File) -> io::Result<bool> {
    if file.metadata()?.len() == 0 {
        return Ok(true);
    }
    let mut last = [0];
    file.seek(SeekFrom::End(-1))?;
    file.read_exact(&mut last)?;
    Ok(last == *b"\n")
}

fn file_error(path: PathBuf, source: io::Error) -> RemoteError {
    RemoteError::File { path, source }
}

/// The name of a server in the form that does not show it, with a new salt.
fn hash_name(name: &str) -> RemoteResult<String> {
    let mut salt = [0; 20];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| RemoteError::Ssh {
            reason: "the system gives no random numbers".to_owned(),
        })?;
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &salt);
    let hash = hmac::sign(&key, name.to_ascii_lowercase().as_bytes());
    let (salt, hash) = (BASE64.encode(salt), BASE64.encode(hash.as_ref()));
    Ok(format!("|1|{salt}|{hash}"))
}

struct Entry {
    is_revoked: bool,
    hosts: Hosts,
    key: PublicKey,
}

enum Hosts {
    Patterns(PatternList),
    Hashed { salt: Vec<u8>, hash: Vec<u8> },
}

impl Hosts {
    fn matches(&self, name: &str) -> bool {
        match self {
            Self::Patterns(patterns) => patterns.matches(name),
            Self::Hashed { salt, hash } => {
                let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, salt);
                hmac::verify(&key, name.to_ascii_lowercase().as_bytes(), hash).is_ok()
            }
        }
    }
}

/// Read a line. Nothing if it has no entry, if its key is of a kind that is not
/// supported, or if the key is that of a certificate authority.
fn parse_entry(line: &str) -> Option<Entry> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let (is_revoked, line) = match take_marker(line) {
        Some(("revoked", rest)) => (true, rest),
        Some(_) => return None,
        None => (false, line),
    };
    let (hosts, key) = take_field(line)?;
    let hosts = match hosts.strip_prefix("|1|") {
        Some(hashed) => parse_hash(hashed)?,
        None => Hosts::Patterns(hosts.split(',').collect()),
    };
    Some(Entry {
        is_revoked,
        hosts,
        key: PublicKey::from_openssh(key).ok()?,
    })
}

/// The name of a marker such as `@revoked`.
fn take_marker(input: &str) -> Option<(&str, &str)> {
    input.strip_prefix('@').and_then(take_field)
}

/// A field, and what comes after the blanks that end it.
fn take_field(input: &str) -> Option<(&str, &str)> {
    input
        .split_once(char::is_whitespace)
        .map(|(field, rest)| (field, rest.trim_start()))
}

/// The salt and the hash of a name, separated by `|`.
fn parse_hash(input: &str) -> Option<Hosts> {
    let (salt, hash) = input.split_once('|')?;
    Some(Hosts::Hashed {
        salt: BASE64.decode(salt).ok()?,
        hash: BASE64.decode(hash).ok()?,
    })
}

#[cfg(test)]
mod tests;
