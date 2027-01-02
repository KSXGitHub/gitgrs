//! How a private key is encrypted.

use pkcs8::{
    EncryptedPrivateKeyInfoRef, SecretDocument,
    pkcs5::{EncryptionScheme, pbes2::Kdf},
};
use russh::keys::{PrivateKey, decode_secret_key};
use traditional::TraditionalKey;

mod traditional;

#[cfg(test)]
mod tests;

/// Decrypt a key. Nothing if the passphrase is wrong.
pub(super) fn decrypt(key: &str, passphrase: &str) -> Option<PrivateKey> {
    match TraditionalKey::parse(key) {
        Some(key) => key.decrypt(passphrase),
        None => decode_secret_key(key, Some(passphrase)).ok(),
    }
}

/// Whether [`decrypt`] knows the cipher of a key. If it does not, the right passphrase is as good
/// as a wrong one.
pub(super) fn is_supported(key: &str) -> bool {
    if key.contains("-----BEGIN ENCRYPTED PRIVATE KEY-----") {
        return is_pkcs8_supported(key);
    }
    if key.contains("DEK-Info: ") {
        return TraditionalKey::parse(key).is_some();
    }
    !PrivateKey::from_openssh(key).is_ok_and(|key| key.cipher().as_str() == "3des-cbc")
}

fn is_pkcs8_supported(key: &str) -> bool {
    let Ok((_, document)) = SecretDocument::from_pem(key) else {
        return false;
    };
    let Ok(EncryptedPrivateKeyInfoRef {
        encryption_algorithm: EncryptionScheme::Pbes2(parameters),
        ..
    }) = document.decode_msg()
    else {
        return false;
    };
    matches!(parameters.kdf, Kdf::Pbkdf2(_) | Kdf::Scrypt(_))
}
