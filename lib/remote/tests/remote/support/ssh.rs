use super::program;
use command_extra::CommandExtra;
use russh::{
    Channel, ChannelId, MethodKind, MethodSet,
    keys::{Algorithm, PrivateKey, PublicKey, key::safe_rng},
    server::{
        self, Auth, ChannelOpenHandle, Config, Msg, PublicKeyOffer, Response, Session,
        VerifiedPublicKey, run_stream,
    },
};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};
use tokio::{io::copy_bidirectional, net, runtime};

/// An SSH server that runs every command with a shell in one directory, and that
/// connects to other servers for its clients.
pub struct SshServer {
    port: u16,
    state: Arc<State>,
}

#[derive(Default)]
pub struct SshOptions {
    pub password: Option<&'static str>,
    /// What the server takes once somebody has used `password`.
    pub next_password: Option<&'static str>,
    /// A question, and the answer that lets a user in.
    pub question: Option<(&'static str, &'static str)>,
    pub keys: Vec<PublicKey>,
    /// Whether a user with a key needs the password as well.
    pub needs_both: bool,
    /// Whether to drop the variable that asks for version 2 of the protocol.
    pub is_old: bool,
    /// Whether the connection stays open after a program has ended, without a word
    /// about how it ended.
    pub is_silent_at_the_end: bool,
    /// What the server proves its identity with, in place of a new key.
    pub host_keys: Vec<PrivateKey>,
    pub runs: Runs,
}

/// What happens to the commands of a user.
#[derive(Clone, Copy, Default)]
pub enum Runs {
    #[default]
    Everything,
    /// A script in place of every command.
    Only(&'static str),
    Nothing,
}

struct State {
    directory: PathBuf,
    options: SshOptions,
    password: Mutex<Option<&'static str>>,
    events: Mutex<Vec<String>>,
}

impl State {
    fn note(&self, event: String) {
        self.events.lock().expect("no panic").push(event);
    }
}

pub fn new_key(algorithm: Algorithm) -> PrivateKey {
    PrivateKey::random(&mut safe_rng(), algorithm).expect("create a key")
}

impl SshServer {
    pub fn start(directory: &Path, mut options: SshOptions) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind to a free port");
        listener.set_nonblocking(true).expect("do not block");
        let port = listener.local_addr().expect("the port").port();
        if options.host_keys.is_empty() {
            options.host_keys.push(new_key(Algorithm::Ed25519));
        }
        let mut config = Config::default();
        config.keys.clone_from(&options.host_keys);
        config.auth_rejection_time = Duration::ZERO;
        let config = Arc::new(config);
        let state = Arc::new(State {
            directory: directory.to_owned(),
            password: Mutex::new(options.password),
            options,
            events: Mutex::default(),
        });
        let shared = Arc::clone(&state);
        // The thread waits for connections until the tests are over.
        thread::spawn(move || {
            let runtime = runtime::Builder::new_current_thread().enable_all().build();
            runtime.expect("a runtime").block_on(async move {
                let listener = net::TcpListener::from_std(listener).expect("a listener");
                while let Ok((stream, _)) = listener.accept().await {
                    let visit = Visit::new(Arc::clone(&shared));
                    let config = Arc::clone(&config);
                    // A client that hangs up is what some of the tests are about.
                    tokio::spawn(async move { run_stream(config, stream, visit).await?.await });
                }
            });
        });
        Self { port, state }
    }

    /// The URL of a repository in the directory of the server.
    pub fn url(&self, repository: &str) -> String {
        let directory = self.state.directory.display();
        format!("ssh://git@127.0.0.1:{}{directory}/{repository}", self.port)
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Take another password from now on.
    pub fn change_password(&self, password: &'static str) {
        *self.state.password.lock().expect("no panic") = Some(password);
    }

    /// The line of a `known_hosts` file about one of the keys of this server.
    pub fn known_hosts_line(&self, key: &PrivateKey) -> String {
        let key = key.public_key().to_openssh().expect("a public key");
        format!("[127.0.0.1]:{} {key}\n", self.port)
    }

    pub fn host_key(&self) -> &PrivateKey {
        &self.state.options.host_keys[0]
    }

    /// Wait until the last event is `event`, and fail if that takes too long.
    pub fn wait_for(&self, event: &str) {
        for _ in 0..1000 {
            if self.events().last().is_some_and(|last| last == event) {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("no “{event}” in {:?}", self.events());
    }

    /// How the users proved who they are, and what they asked for.
    pub fn events(&self) -> Vec<String> {
        self.state.events.lock().expect("no panic").clone()
    }
}

/// What one client does.
struct Visit {
    state: Arc<State>,
    has_shown_key: bool,
    variables: BTreeMap<String, String>,
    inputs: BTreeMap<ChannelId, Sender<Vec<u8>>>,
}

impl Visit {
    fn new(state: Arc<State>) -> Self {
        Self {
            state,
            has_shown_key: false,
            variables: BTreeMap::new(),
            inputs: BTreeMap::new(),
        }
    }

    fn refuse(&self, partial_success: bool) -> Auth {
        let options = &self.state.options;
        let allows_password = !options.needs_both || self.has_shown_key;
        let methods = [
            (MethodKind::PublicKey, !options.keys.is_empty()),
            (
                MethodKind::Password,
                options.password.is_some() && allows_password,
            ),
            (MethodKind::KeyboardInteractive, options.question.is_some()),
        ];
        let allowed = methods.iter().filter(|(_, is_allowed)| *is_allowed);
        let allowed = allowed.map(|(method, _)| *method).collect::<Vec<_>>();
        Auth::Reject {
            proceed_with_methods: Some(MethodSet::from(allowed.as_slice())),
            partial_success,
        }
    }

    fn run(&self, command: &str) -> Child {
        let mut shell = program("sh")
            .with_args(["-c", command])
            .with_current_dir(&self.state.directory)
            .with_stdin(Stdio::piped())
            .with_stdout(Stdio::piped())
            .with_stderr(Stdio::piped());
        if !self.state.options.is_old {
            shell = shell.with_envs(&self.variables);
        }
        shell.spawn().expect("run a shell")
    }
}

impl server::Handler for Visit {
    type Error = russh::Error;

    async fn auth_none(&mut self, _: &str) -> Result<Auth, Self::Error> {
        Ok(self.refuse(false))
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        let mut expected = self.state.password.lock().expect("no panic");
        let is_right = *expected == Some(password);
        if is_right {
            *expected = self.state.options.next_password.or(*expected);
        }
        drop(expected);
        self.state.note(format!("password of {user}: {is_right}"));
        Ok(if is_right {
            Auth::Accept
        } else {
            self.refuse(false)
        })
    }

    async fn auth_publickey_offered(
        &mut self,
        _: &str,
        offer: PublicKeyOffer<'_>,
    ) -> Result<Auth, Self::Error> {
        let mut keys = self.state.options.keys.iter();
        let is_known = keys.any(|key| key.key_data() == offer.public_key.key_data());
        Ok(if is_known {
            Auth::Accept
        } else {
            self.refuse(false)
        })
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        self.state.note(format!("{} key of {user}", key.algorithm));
        self.has_shown_key = true;
        Ok(if self.state.options.needs_both {
            self.refuse(true)
        } else {
            Auth::Accept
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _: &str,
        response: Option<Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let Some((question, expected)) = self.state.options.question else {
            return Ok(self.refuse(false));
        };
        let Some(answers) = response else {
            return Ok(Auth::Partial {
                name: Cow::Borrowed(""),
                instructions: Cow::Borrowed("Two things:"),
                prompts: Cow::Owned(vec![
                    (Cow::Borrowed("Anything? "), true),
                    (Cow::Borrowed(question), false),
                ]),
            });
        };
        let answers = answers.collect::<Vec<_>>();
        let is_right = answers
            .last()
            .is_some_and(|answer| answer.as_ref() == expected.as_bytes());
        self.state
            .note(format!("{} answers of {user}: {is_right}", answers.len()));
        Ok(if is_right {
            Auth::Accept
        } else {
            self.refuse(false)
        })
    }

    async fn channel_open_session(
        &mut self,
        _: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<Msg>,
        host: &str,
        port: u32,
        _: &str,
        _: u32,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.state.note(format!("tunnel to {host}"));
        let port = u16::try_from(port).expect("a port");
        let mut server = net::TcpStream::connect((host, port)).await?;
        reply.accept().await;
        tokio::spawn(async move {
            copy_bidirectional(&mut channel.into_stream(), &mut server)
                .await
                .ok()
        });
        Ok(())
    }

    async fn env_request(
        &mut self,
        _: ChannelId,
        name: &str,
        value: &str,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.variables.insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel_id: ChannelId,
        command: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let command = String::from_utf8_lossy(command);
        self.state.note(format!("run {command}"));
        let mut child = match self.state.options.runs {
            Runs::Everything => self.run(&command),
            Runs::Only(script) => self.run(script),
            Runs::Nothing => return session.channel_failure(channel_id),
        };
        session.channel_success(channel_id)?;
        let (sender, receiver) = channel::<Vec<u8>>();
        self.inputs.insert(channel_id, sender);
        let mut input = child.stdin.take().expect("a pipe");
        // A program that ends early does not read all of it.
        thread::spawn(move || {
            receiver
                .iter()
                .try_for_each(|bytes| input.write_all(&bytes))
        });
        let client = Client {
            state: Arc::clone(&self.state),
            handle: session.handle(),
            channel: channel_id,
            runtime: runtime::Handle::current(),
        };
        thread::spawn(move || client.serve(child));
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(input) = self.inputs.get(&channel) {
            // The program may have ended.
            input.send(data.to_vec()).ok();
        }
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.inputs.remove(&channel);
        Ok(())
    }
}

/// Where the output of a program goes.
#[derive(Clone)]
struct Client {
    state: Arc<State>,
    handle: server::Handle,
    channel: ChannelId,
    runtime: runtime::Handle,
}

impl Client {
    fn serve(&self, mut child: Child) {
        let errors = child.stderr.take().expect("a pipe");
        let client = self.clone();
        let errors = thread::spawn(move || {
            client.forward(errors, async |client, bytes| {
                let Client {
                    handle, channel, ..
                } = client;
                handle.extended_data(*channel, 1, bytes).await.is_ok()
            })
        });
        let output = child.stdout.take().expect("a pipe");
        self.forward(output, async |client, bytes| {
            client.handle.data(client.channel, bytes).await.is_ok()
        });
        errors.join().expect("no panic");
        let status = child.wait().expect("the program ends");
        let status = status.code().map(u32::try_from).and_then(Result::ok);
        self.runtime.block_on(async {
            let Self {
                handle, channel, ..
            } = self;
            // The client may have hung up.
            if self.state.options.is_silent_at_the_end {
                handle.eof(*channel).await.ok();
                self.state.note("end".to_owned());
                return;
            }
            handle
                .exit_status_request(*channel, status.unwrap_or(255))
                .await
                .ok();
            handle.eof(*channel).await.ok();
            handle.close(*channel).await.ok();
        });
    }

    fn forward(&self, mut source: impl Read, send: impl AsyncFn(&Self, Vec<u8>) -> bool) {
        let mut buffer = vec![0; 32 * 1024];
        while let Ok(count @ 1..) = source.read(&mut buffer) {
            if !self.runtime.block_on(send(self, buffer[..count].to_vec())) {
                return;
            }
        }
    }
}
