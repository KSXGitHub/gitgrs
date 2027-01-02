use super::{
    host_key::{HostKeyCheck, library_error},
    keys::{Agent, Identity, KeyFile, PrivateHalf, identities},
    runner::Runner,
    target::Target,
};
use crate::{
    Credential, PassphraseRequest, PasswordAnswer, PasswordRefusal, PasswordRequest, RemoteError,
    RemoteResult, Secret, Session, credentials::gave_up,
};
use russh::{
    MethodKind, MethodSet, SendError, Signer,
    client::{AuthResult, Handle, KeyboardInteractiveAuthResponse, Prompt as Question},
    keys::{
        Algorithm, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey,
        agent::{AgentIdentity, client::AgentClient},
        decode_secret_key,
    },
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// How long a server, or an agent that waits for a touch of a security key, may
/// take for one answer.
const ANSWER_LIMIT: Duration = Duration::from_mins(2);

pub(super) type Connection = Handle<HostKeyCheck>;

/// Proves to a server who the user is.
pub(super) struct Login<'a> {
    runner: &'a Runner,
    session: &'a Session,
    target: &'a Target,
    connection: Connection,
    agent: Option<Agent>,
    /// The signature to use with an RSA key, once the server was asked.
    rsa_hash: Option<HashAlg>,
    /// Whether the server refused something that the user typed.
    has_refused: bool,
    /// A key that the server may want, and that only another program can open.
    unsupported: Option<PathBuf>,
}

impl<'a> Login<'a> {
    pub(super) fn new(
        runner: &'a Runner,
        session: &'a Session,
        target: &'a Target,
        connection: Connection,
    ) -> Self {
        Self {
            runner,
            session,
            target,
            connection,
            agent: None,
            rsa_hash: None,
            has_refused: false,
            unsupported: None,
        }
    }

    /// Try every key, and then ask the user for as long as the server allows it.
    pub(super) fn run(mut self) -> RemoteResult<Connection> {
        let user = self.target.user.clone();
        let mut result =
            self.ask_server(async |connection| connection.authenticate_none(user).await)?;
        let held = self.ask_agent()?;
        let mut identities = identities(self.target, held).into_iter();
        loop {
            self.session.check_cancelled()?;
            let methods = match result {
                AuthResult::Success => return Ok(self.connection),
                AuthResult::Failure {
                    remaining_methods, ..
                } => remaining_methods,
            };
            let identity = methods
                .contains(&MethodKind::PublicKey)
                .then(|| identities.next())
                .flatten();
            result = if let Some(identity) = identity {
                self.try_identity(identity, methods)?
            } else if methods.contains(&MethodKind::Password) {
                self.try_password()?
            } else if methods.contains(&MethodKind::KeyboardInteractive) {
                self.answer_questions()?
            } else {
                return Err(self.no_way_left());
            };
        }
    }

    fn no_way_left(&self) -> RemoteError {
        if self.has_refused || self.unsupported.is_some() {
            return self.gave_up();
        }
        RemoteError::NoAcceptedKey {
            host: self.target.address.host.clone(),
        }
    }

    /// Why there is no login if the user does not go on.
    fn gave_up(&self) -> RemoteError {
        match &self.unsupported {
            Some(file) => RemoteError::UnsupportedKey { file: file.clone() },
            None => gave_up(&self.target.url, self.has_refused),
        }
    }

    fn ask_server<Answer>(
        &mut self,
        question: impl AsyncFnOnce(&mut Connection) -> Result<Answer, russh::Error>,
    ) -> RemoteResult<Answer> {
        let address = &self.target.address;
        self.runner
            .wait(
                &address.to_string(),
                ANSWER_LIMIT,
                question(&mut self.connection),
            )?
            .map_err(|error| library_error(address, error))
    }

    /// The identities that the agent holds. An agent that does not answer holds
    /// none.
    fn ask_agent(&mut self) -> RemoteResult<Vec<AgentIdentity>> {
        let Some(socket) = self.target.agent() else {
            return Ok(Vec::new());
        };
        let held = self.runner.wait("the SSH agent", ANSWER_LIMIT, async {
            let mut agent = AgentClient::connect_uds(socket).await.ok()?;
            let held = agent.request_identities().await.ok()?;
            Some((agent, held))
        })?;
        Ok(held
            .map(|(agent, held)| {
                self.agent = Some(agent);
                held
            })
            .unwrap_or_default())
    }

    /// Offer a key. A key that cannot be used leaves `methods` as they were.
    fn try_identity(&mut self, identity: Identity, methods: MethodSet) -> RemoteResult<AuthResult> {
        let result = match identity {
            Identity::Agent(identity) => self.try_held_key(*identity)?,
            Identity::File(file) => self.try_file(file)?,
        };
        Ok(result.unwrap_or(AuthResult::Failure {
            remaining_methods: methods,
            partial_success: false,
        }))
    }

    /// Nothing if the agent does not sign.
    fn try_held_key(&mut self, identity: AgentIdentity) -> RemoteResult<Option<AuthResult>> {
        let hash = self.hash_for(&identity.public_key())?;
        let user = self.target.user.clone();
        let Some(agent) = &mut self.agent else {
            return Ok(None);
        };
        let connection = &mut self.connection;
        let result = self.runner.wait("the SSH agent", ANSWER_LIMIT, async {
            match identity {
                AgentIdentity::PublicKey { key, .. } => {
                    connection
                        .authenticate_publickey_with(user, key, hash, agent)
                        .await
                }
                AgentIdentity::Certificate { certificate, .. } => {
                    connection
                        .authenticate_certificate_with(user, certificate, hash, agent)
                        .await
                }
            }
        })?;
        Ok(result.ok())
    }

    /// Nothing if the server does not want the key, so that the user is asked
    /// for the passphrase of a key that is of use alone.
    fn try_file(&mut self, file: KeyFile) -> RemoteResult<Option<AuthResult>> {
        let key = match file.private {
            PrivateHalf::Plain(key) => key,
            PrivateHalf::Encrypted(text) => {
                if !self.may_be_wanted(file.public)? {
                    return Ok(None);
                }
                self.decrypt(&file.path, &text)?.into()
            }
            PrivateHalf::Unsupported => {
                if self.may_be_wanted(file.public)? {
                    self.unsupported = Some(file.path);
                }
                return Ok(None);
            }
        };
        let hash = self.hash_for(key.public_key())?;
        let key = PrivateKeyWithHashAlg::new(key, hash);
        let user = self.target.user.clone();
        self.ask_server(async |connection| connection.authenticate_publickey(user, key).await)
            .map(Some)
    }

    /// Whether the server wants a key, as far as its public half is known.
    fn may_be_wanted(&mut self, key: Option<PublicKey>) -> RemoteResult<bool> {
        let Some(key) = key else {
            return Ok(true);
        };
        let hash = self.hash_for(&key)?;
        let user = self.target.user.clone();
        self.ask_server(async |connection| {
            let result = connection
                .authenticate_publickey_with(user, key, hash, &mut Inquiry)
                .await;
            Ok(matches!(result, Err(Interest::Wanted)))
        })
    }

    /// The kind of signature for a key, which is a choice for RSA alone.
    fn hash_for(&mut self, key: &PublicKey) -> RemoteResult<Option<HashAlg>> {
        if !matches!(key.algorithm(), Algorithm::Rsa { .. }) {
            return Ok(None);
        }
        if self.rsa_hash.is_none() {
            let best =
                self.ask_server(async |connection| connection.best_supported_rsa_hash().await)?;
            self.rsa_hash = best.flatten().or(Some(HashAlg::Sha256));
        }
        Ok(self.rsa_hash)
    }

    fn decrypt(&self, path: &Path, text: &str) -> RemoteResult<PrivateKey> {
        let credentials = &self.session.credentials;
        let name = format!("passphrase of {}", path.display());
        let decrypt = |passphrase: &Secret| decode_secret_key(text, Some(passphrase.expose())).ok();
        let known = credentials.recall(&name);
        if let Some(key) = known.and_then(|known| decrypt(&known.password)) {
            return Ok(key);
        }
        let mut refused = false;
        loop {
            let answer = credentials.prompt().passphrase(&PassphraseRequest {
                key_file: path.to_path_buf(),
                refused,
            });
            self.session.check_cancelled()?;
            let password = answer.ok_or_else(|| gave_up(&self.target.url, false))?;
            if let Some(key) = decrypt(&password) {
                let user = self.target.user.clone();
                let answer = PasswordAnswer {
                    credential: Credential { user, password },
                    is_remembered: true,
                };
                credentials.keep(name, answer);
                return Ok(key);
            }
            refused = true;
        }
    }

    fn try_password(&mut self) -> RemoteResult<AuthResult> {
        let name = format!("ssh://{}@{}", self.target.user, self.target.address);
        let credentials = &self.session.credentials;
        let (credential, answer) = match credentials.recall(&name) {
            Some(known) => (known, None),
            None => {
                let answer = self.ask_user(None)?;
                (answer.credential.clone(), Some(answer))
            }
        };
        let user = self.target.user.clone();
        let password = credential.password.expose().to_owned();
        let result = self.ask_server(async |connection| {
            connection.authenticate_password(user, password).await
        })?;
        let is_right = match &result {
            AuthResult::Success => true,
            AuthResult::Failure {
                partial_success, ..
            } => *partial_success,
        };
        if is_right {
            if let Some(answer) = answer {
                credentials.keep(name, answer);
            }
        } else {
            credentials.forget(&name);
            self.has_refused = true;
        }
        Ok(result)
    }

    fn ask_user(&self, question: Option<String>) -> RemoteResult<PasswordAnswer> {
        let request = PasswordRequest {
            url: self.target.url.clone(),
            user: Some(self.target.user.clone()),
            question,
            refusal: self.has_refused.then_some(PasswordRefusal::Wrong),
            has_helper: false,
        };
        let answer = self.session.credentials.prompt().user_password(&request);
        self.session.check_cancelled()?;
        answer.ok_or_else(|| self.gave_up())
    }

    /// Pass the questions of the server on to the user.
    fn answer_questions(&mut self) -> RemoteResult<AuthResult> {
        let user = self.target.user.clone();
        let mut reply = self.ask_server(async |connection| {
            connection
                .authenticate_keyboard_interactive_start(user, None)
                .await
        })?;
        loop {
            reply = match reply {
                KeyboardInteractiveAuthResponse::Success => return Ok(AuthResult::Success),
                KeyboardInteractiveAuthResponse::Failure {
                    remaining_methods,
                    partial_success,
                } => {
                    self.has_refused = !partial_success;
                    return Ok(AuthResult::Failure {
                        remaining_methods,
                        partial_success,
                    });
                }
                KeyboardInteractiveAuthResponse::InfoRequest {
                    instructions,
                    prompts,
                    ..
                } => {
                    let answers = prompts
                        .iter()
                        .map(|question| self.answer(&instructions, question))
                        .collect::<RemoteResult<Vec<_>>>()?;
                    self.ask_server(async |connection| {
                        connection
                            .authenticate_keyboard_interactive_respond(answers)
                            .await
                    })?
                }
            };
        }
    }

    fn answer(&self, instructions: &str, question: &Question) -> RemoteResult<String> {
        let answer = self.ask_user(Some(wording(instructions, question)))?;
        Ok(answer.credential.password.expose().to_owned())
    }
}

fn wording(instructions: &str, question: &Question) -> String {
    format!("{}\n{}", instructions.trim(), question.prompt.trim())
        .trim()
        .to_owned()
}

/// Asks a server whether it would take a signature, and never gives one.
struct Inquiry;

/// How an [`Inquiry`] ends where the server does not refuse the key.
enum Interest {
    Wanted,
    ConnectionClosed,
}

impl From<SendError> for Interest {
    fn from(_: SendError) -> Self {
        Self::ConnectionClosed
    }
}

impl Signer for Inquiry {
    type Error = Interest;

    async fn auth_sign(
        &mut self,
        _: &AgentIdentity,
        _: Option<HashAlg>,
        _: Vec<u8>,
    ) -> Result<Vec<u8>, Interest> {
        Err(Interest::Wanted)
    }
}
