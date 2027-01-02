//! How a private key is encrypted.

use pkcs8::{
    EncryptedPrivateKeyInfoRef, SecretDocument,
    pkcs5::{
        EncryptionScheme,
        pbes2::{Kdf, Pbkdf2Prf},
    },
};
use russh::keys::PrivateKey;

#[cfg(test)]
mod tests;

/// Whether the library can decrypt a key. If it cannot, it refuses the right passphrase as it
/// refuses a wrong one.
pub(super) fn is_supported(key: &str) -> bool {
    if key.contains("-----BEGIN ENCRYPTED PRIVATE KEY-----") {
        return is_pkcs8_supported(key);
    }
    let cipher = key.lines().find_map(|line| line.strip_prefix("DEK-Info: "));
    match cipher {
        Some(cipher) => {
            cipher.starts_with("AES-128-CBC,") && key.contains("-----BEGIN RSA PRIVATE KEY-----")
        }
        None => !PrivateKey::from_openssh(key).is_ok_and(|key| key.cipher().as_str() == "3des-cbc"),
    }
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
    match parameters.kdf {
        Kdf::Pbkdf2(parameters) => parameters.prf != Pbkdf2Prf::HmacWithSha1,
        Kdf::Scrypt(_) => true,
        _ => false,
    }
}
