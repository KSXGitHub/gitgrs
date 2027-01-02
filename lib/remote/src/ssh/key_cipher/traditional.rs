//! Keys that OpenSSL writes in the traditional form, as `ssh-keygen -m PEM` does.

use aes::{
    Aes128, Aes192, Aes256,
    cipher::{BlockCipherDecrypt, BlockModeDecrypt, KeyInit, KeyIvInit, block_padding::Pkcs7},
};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use cbc::Decryptor;
use russh::keys::{PrivateKey, decode_secret_key};
use zeroize::Zeroizing;

#[derive(Clone, Copy)]
enum Cipher {
    Aes128,
    Aes192,
    Aes256,
}

pub(super) struct TraditionalKey {
    /// What is between `BEGIN` and `PRIVATE KEY`.
    kind: &'static str,
    cipher: Cipher,
    start: [u8; 16],
    encrypted: Vec<u8>,
}

impl TraditionalKey {
    /// Nothing if the key has another form, or a cipher that is not known here.
    pub(super) fn parse(text: &str) -> Option<Self> {
        let kind = ["RSA", "EC"]
            .into_iter()
            .find(|kind| text.contains(&format!("-----BEGIN {kind} PRIVATE KEY-----")))?;
        let mut lines = text.lines();
        let description = lines.find_map(|line| line.strip_prefix("DEK-Info: "))?;
        let (cipher, start) = description.trim().split_once(',')?;
        let body: String = lines
            .take_while(|line| !line.starts_with("-----"))
            .collect();
        Some(Self {
            kind,
            cipher: match cipher {
                "AES-128-CBC" => Cipher::Aes128,
                "AES-192-CBC" => Cipher::Aes192,
                "AES-256-CBC" => Cipher::Aes256,
                _ => return None,
            },
            start: u128::from_str_radix(start, 16).ok()?.to_be_bytes(),
            encrypted: BASE64.decode(body.trim()).ok()?,
        })
    }

    /// Nothing if the passphrase is wrong.
    pub(super) fn decrypt(&self, passphrase: &str) -> Option<PrivateKey> {
        let hashes = self.hashes(passphrase);
        let plain = match self.cipher {
            Cipher::Aes128 => self.decrypt_with::<Aes128>(hashes.get(..16)?),
            Cipher::Aes192 => self.decrypt_with::<Aes192>(hashes.get(..24)?),
            Cipher::Aes256 => self.decrypt_with::<Aes256>(hashes.as_slice()),
        }?;
        let (kind, body) = (self.kind, Zeroizing::new(BASE64.encode(&*plain)));
        let text = format!(
            "-----BEGIN {kind} PRIVATE KEY-----\n{}\n-----END {kind} PRIVATE KEY-----\n",
            *body,
        );
        decode_secret_key(&Zeroizing::new(text), None).ok()
    }

    /// As many bytes as the longest key takes, made as `EVP_BytesToKey` of OpenSSL does.
    fn hashes(&self, passphrase: &str) -> Zeroizing<[u8; 32]> {
        let salt = self.start.iter().copied().take(8).collect::<Vec<_>>();
        let first = md5::compute(Zeroizing::new([passphrase.as_bytes(), &salt].concat()));
        let second = [first.as_slice(), passphrase.as_bytes(), &salt].concat();
        let second = md5::compute(Zeroizing::new(second));
        let mut hashes = Zeroizing::new([0; 32]);
        let bytes = first.iter().chain(second.iter());
        hashes
            .iter_mut()
            .zip(bytes)
            .for_each(|(place, byte)| *place = *byte);
        hashes
    }

    fn decrypt_with<Aes>(&self, key: &[u8]) -> Option<Zeroizing<Vec<u8>>>
    where
        Aes: BlockCipherDecrypt + KeyInit,
        Decryptor<Aes>: KeyIvInit + BlockModeDecrypt,
    {
        let decryptor = Decryptor::<Aes>::new_from_slices(key, &self.start).ok()?;
        let mut buffer = Zeroizing::new(self.encrypted.clone());
        let length = decryptor.decrypt_padded::<Pkcs7>(&mut buffer).ok()?.len();
        buffer.truncate(length);
        Some(buffer)
    }
}
