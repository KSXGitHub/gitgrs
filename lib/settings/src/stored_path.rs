use derive_more::{AsRef, From, Into};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

/// A path, which TOML can only hold as text if it is UTF-8.
#[derive(AsRef, Clone, Debug, Deserialize, Eq, From, Hash, Into, PartialEq, Serialize)]
#[as_ref(Path)]
#[serde(from = "Spelling", into = "Spelling")]
pub struct StoredPath(pub PathBuf);

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Spelling {
    Text(String),
    Bytes(Vec<u8>),
}

impl From<Spelling> for StoredPath {
    fn from(spelling: Spelling) -> Self {
        Self(match spelling {
            Spelling::Text(text) => text.into(),
            Spelling::Bytes(bytes) => OsString::from_vec(bytes).into(),
        })
    }
}

impl From<StoredPath> for Spelling {
    fn from(path: StoredPath) -> Self {
        let path: PathBuf = path.into();
        match path.to_str() {
            Some(text) => Self::Text(text.to_owned()),
            None => Self::Bytes(path.as_os_str().as_bytes().to_owned()),
        }
    }
}
