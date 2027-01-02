use super::is_supported;
use russh::keys::decode_secret_key;

/// Written by `openssl pkcs8 -topk8 -v2 aes-256-cbc -v2prf hmacWithSHA256`.
const PBKDF2_SHA256: &str = "\
-----BEGIN ENCRYPTED PRIVATE KEY-----
MIGbMFcGCSqGSIb3DQEFDTBKMCkGCSqGSIb3DQEFDDAcBAgJIZhTAtnj0wICCAAw
DAYIKoZIhvcNAgkFADAdBglghkgBZQMEASoEEPTUPiSjILCtOOXRkIm5jSMEQO+v
fr31uCFpppyyCx2RCkDKKH1HY/92Pogr6jgkzEaq8NLmbAnBryEBWqOklQYBnU5s
Wd3IhxpZQlfLQzC9wdw=
-----END ENCRYPTED PRIVATE KEY-----
";

/// Written by `openssl pkcs8 -topk8 -v2 aes-256-cbc -v2prf hmacWithSHA1`.
const PBKDF2_SHA1: &str = "\
-----BEGIN ENCRYPTED PRIVATE KEY-----
MIGNMEkGCSqGSIb3DQEFDTA8MBsGCSqGSIb3DQEFDDAOBAg6FLKV6jPJEQICCAAw
HQYJYIZIAWUDBAEqBBAqs2xaou4V74JvkAO+iEtfBEB4fGZqA0zwLRRnNp3YXySG
4sT55giCuQRi7EBgQlH/2yo99W5dmHQqd04R1P7CI5Kf2CC5AFny0miZGO8/tbn7
-----END ENCRYPTED PRIVATE KEY-----
";

/// Written by `openssl pkcs8 -topk8 -v2 des3`.
const PBES2_3DES: &str = "\
-----BEGIN ENCRYPTED PRIVATE KEY-----
MIHjME4GCSqGSIb3DQEFDTBBMCkGCSqGSIb3DQEFDDAcBAgTu4KL56qJAAICCAAw
DAYIKoZIhvcNAgkFADAUBggqhkiG9w0DBwQItvlP4Bwq9XYEgZBQ1ZgpDnhqrOsq
kNh4fJ+oqyhrb34fC2x2f75esiRxr8B5IynR42rID9L5c43qBAk1n2WnfjMEHIit
IAIB+Ac1bMsxdvYSQYYdd6o9vNKMITUYCv7/K7gjoPYVcSjs8M64MP3izoVKpN0t
EJilJI/T3IrHKi3iJZCIexlQnBr0zNLjiJNFWalSUJ7Of6/MkbE=
-----END ENCRYPTED PRIVATE KEY-----
";

/// Written by `ssh-keygen -t ed25519 -Z 3des-cbc`.
const OPENSSH_3DES: &str = "\
-----BEGIN OPENSSH PRIVATE KEY-----
b3BlbnNzaC1rZXktdjEAAAAACDNkZXMtY2JjAAAABmJjcnlwdAAAABgAAAAQA+lzbmY41x
37p80mVR6yBgAAABgAAAABAAAAMwAAAAtzc2gtZWQyNTUxOQAAACAolZgxxDq4/hX6o1aq
sEIZeD3zsdl7wf7jZcPM+Jk56QAAAIgGnUrZMm5euaL/Y/liMDIOeF/wyf+YoyL0kjhNcq
qWD7/WECVRLzHzGXLvGZIxnas/6s/gUGb3OkxlmNXpd9Vh6dSULj1Kv0Kt1IEWiUr+sh0a
0z0OhAbDPpdtZ3yP/USMBz/a4MKAq35c2hkCGfCtppOHMhRv/Lgv6/B95+MFa1eFX0GLI5
pc
-----END OPENSSH PRIVATE KEY-----
";

/// Written by `ssh-keygen -t ed25519`.
const OPENSSH: &str = "\
-----BEGIN OPENSSH PRIVATE KEY-----
b3BlbnNzaC1rZXktdjEAAAAACmFlczI1Ni1jdHIAAAAGYmNyeXB0AAAAGAAAABCQCIorxc
b1KX7qc25uWokHAAAAGAAAAAEAAAAzAAAAC3NzaC1lZDI1NTE5AAAAIP51AKQubef0q6h1
oLrrlGJhHHtKEMO7KE9NcJebVNa3AAAAkAdvWcMIP2zRiL05qyY4T2TqDBW5k5ARVZLEGa
gTHKaFpBMEds6magvv3nSqBcoa4TA0DvmM8+y11rjFP8M0/Xjpt4iU+XI15fNjWQh+mCXi
kvk4FdqDwrXYsmmBkJma4VI/3Agz/KOhw4aDKxBv849kWVPzFuE5hIbEUOuL5nOAS7W/cB
aQ9K+aAcFcpaU2Cg==
-----END OPENSSH PRIVATE KEY-----
";

/// The passphrase of each key is `secret`.
#[test]
fn a_key_is_supported_if_its_passphrase_opens_it() {
    for (key, expected) in [
        (PBKDF2_SHA256, true),
        (PBKDF2_SHA1, true),
        (PBES2_3DES, false),
        (OPENSSH, true),
        (OPENSSH_3DES, false),
    ] {
        assert_eq!(is_supported(key), expected, "{key}");
        let opened = decode_secret_key(key, Some("secret"));
        assert_eq!(opened.is_ok(), expected, "{key}");
    }
}

#[test]
fn a_traditional_key_is_supported_if_it_is_of_rsa_and_has_one_cipher() {
    for (kind, cipher, expected) in [
        ("RSA", "AES-128-CBC", true),
        ("RSA", "AES-256-CBC", false),
        ("RSA", "DES-EDE3-CBC", false),
        ("EC", "AES-128-CBC", false),
    ] {
        let key = format!(
            "-----BEGIN {kind} PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\n\
             DEK-Info: {cipher},00\n\nAAAA\n-----END {kind} PRIVATE KEY-----\n",
        );
        assert_eq!(is_supported(&key), expected, "{kind} {cipher}");
    }
}
