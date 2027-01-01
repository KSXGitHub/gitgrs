use std::fmt;
use zeroize::Zeroizing;

/// A password or a passphrase. It is not shown by `Debug`, and its memory is
/// cleared when it is dropped.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(secret: impl Into<String>) -> Self {
        Self(Zeroizing::new(secret.into()))
    }

    /// The secret itself.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(..)")
    }
}

/// A user name and the password that goes with it.
#[derive(Clone, Debug)]
pub struct Credential {
    pub user: String,
    pub password: Secret,
}
