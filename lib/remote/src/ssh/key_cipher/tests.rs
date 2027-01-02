use super::{decrypt, is_supported};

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

/// Written by `ssh-keygen -t ecdsa -m PEM`, which takes AES-128.
const EC_AES128: &str = "\
-----BEGIN EC PRIVATE KEY-----
Proc-Type: 4,ENCRYPTED
DEK-Info: AES-128-CBC,FD53B87F0CB47E52A62B12FDF3C70C8E

G8wvWS9MRxV6tfaOGhfUERJHYc9TJMJYR68Zwzk9X6+x0ZsyxyNzSPAISCPAe61O
QSoQvg40qmbcKVw15yvmNK9X05fM0cumoq5MVHZgYncVgz5vHSMIBPleNm43C007
DjQqRYln8l9ME5OzCy27ujtmLV+3ExqKKQfatnjs+28=
-----END EC PRIVATE KEY-----
";

/// Written by `openssl ec -aes192`.
const EC_AES192: &str = "\
-----BEGIN EC PRIVATE KEY-----
Proc-Type: 4,ENCRYPTED
DEK-Info: AES-192-CBC,4B369883B0A88869BC732A5124367E96

ECbz1vkcaYJoHPVfTGyowJ2cnSVq5k+gujYlUxVRnCfm6mg5MMainKuwXmcRAObT
vWIp5ZAXoFy8EL26KpEjZqQjTx/SylfL7jdF91du1m/MgTTbmer5bqcYXyqg+9Ij
xAhJixxSL8Q51IHB4kk/jO4BpqInOp3YVsKmJSAaP2Q=
-----END EC PRIVATE KEY-----
";

/// Written by `openssl ec -aes256`.
const EC_AES256: &str = "\
-----BEGIN EC PRIVATE KEY-----
Proc-Type: 4,ENCRYPTED
DEK-Info: AES-256-CBC,46296C1C3DEFCACA8D4B66EAF1AEEE24

SfrMx0TB6VnaLh1RiQp1O3Rq81z1H7Iaw9hTAEK0ybh2JHdY2vZDPGj60NW9z3CL
6GHeVfAzSw21Ok4nFu5v34L9sSmGoOOtZ5/kjWy6RRVEWk7mu73avs0Vle+py0es
MI3xIjH2g7vaRFwSKP9OxETEFW1OBjouAQtKexdlxoQ=
-----END EC PRIVATE KEY-----
";

/// Written by `openssl ec -des3`.
const EC_3DES: &str = "\
-----BEGIN EC PRIVATE KEY-----
Proc-Type: 4,ENCRYPTED
DEK-Info: DES-EDE3-CBC,32A62AE39FEE0947

yxctZq4dAwvMDrO5J4Z/N3804TMEfW8Ay+cdJjoWoQTM8wjskCkh7YlwrqFxFnS9
WuH+bs11CJKyhhwCZscXjma0jgk8fSKA6XSsfknNEZjSCTaUBBc+BR03ud9WnsPe
shbDNWCuDqI08cVzHGTo26fJsLZ2G/LwImvcj2Kawbo=
-----END EC PRIVATE KEY-----
";

/// Written by `ssh-keygen -t rsa -b 1024 -m PEM`.
const RSA_AES128: &str = "\
-----BEGIN RSA PRIVATE KEY-----
Proc-Type: 4,ENCRYPTED
DEK-Info: AES-128-CBC,71768F439473F74681E0A2F0BB3D19DA

AHYw92zvvJUkmjRQ8xUK7KMMroodigugH55yYlfHAG6jFdw4CV+HugpFLcFPVR2q
wy4i4zZvDcLqIVD+Obc7DKITywHdSm0ORbC1REY4wWw6VrRTG1/4NxDP7fJ/xDlY
t1y9twPlWPiogalAlH71oNU3wr1V3AtVZa490KPAqq3TKxpue9dViB0bq3f0lMpy
WtBu5npxKUn3LUL+6a8LgkwtdGI3Hw2tk+ssxmb7jYv1vgNXJXuRLyqK0NCN30IX
+N7ZQK2D+5wtSuDCjqUO/B1y2RXtJo/TLc4lWKJb/Mw7LOd/MBJ6HBBmXvpOuldf
hyZK7T+A9Pyck+y6CgW/av+zGpJ4Uj4d4kyVhIbnYMA1rWX2nAtKLOGHBjSIR6dd
Ckjrmbb0PQy8I+tU2rmyQOGfNZijwFWutO263HG9W6FNMdNjDnGyYtm3e2m7ibx8
H7z2k3jer4erbshPAC52MzKIvCasKVmFGw75G4EyCGqHFb+GfejRQ/EQI4bjyiBu
EnL5juJTk2hDAxQNpXbuqr9bUaR3mk4n6o9GlRw6P98o0sXqZnerhGdAin0wIo71
rGlKuP6YlZ/rv+F4roYLe9mG3pHiVPNNuVbqX48kq7nSvxxcM6xbQrDuTmPZWgQF
1s8fkaCPMKYbQACCMibRf5eIG/hMCR98TTqSzvaUwm8gz2JOfoQIaQEBbBBZoPAg
p9/F5HTzZTsXF8Foo6kNgJx3HcG7tqmzjrJ3NZZ1Q574DK6pFY3T196GZclW3RnQ
sFe9nNTmljuTv1wbW5521F+0G1kf7Q784lX1RRu4MzWB01WAa3zsvUHomZClph1u
-----END RSA PRIVATE KEY-----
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
        (EC_AES128, true),
        (EC_AES192, true),
        (EC_AES256, true),
        (EC_3DES, false),
        (RSA_AES128, true),
    ] {
        assert_eq!(is_supported(key), expected, "{key}");
        assert_eq!(decrypt(key, "secret").is_some(), expected, "{key}");
        assert!(decrypt(key, "wrong").is_none(), "{key}");
    }
}

#[test]
fn a_damaged_traditional_key_is_not_opened() {
    let damaged = [
        EC_AES256.replace("AES-256-CBC,", "AES-256-CBC,x"),
        EC_AES256.replace("AES-256-CBC,", "AES-256-CBC"),
        EC_AES256.replace("-----END", "=\n-----END"),
        EC_AES256.replace("DEK-Info", "Another"),
    ];
    for key in damaged {
        assert!(decrypt(&key, "secret").is_none(), "{key}");
    }
}
