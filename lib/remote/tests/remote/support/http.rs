use super::program;
use command_extra::CommandExtra;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{ChildStdout, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

/// The size of an answer that a `/stalling/` path does not send as a whole.
const LARGE_ANSWER: usize = 10_000;

/// Serves the repositories below a directory with `git http-backend`.
///
/// The start of a path can change what happens to the rest of it: `/moved/`
/// redirects to the rest, `/silent/` never gives an answer, and `/stalling/`
/// sends half of a large answer. As a proxy, this serves the same repositories
/// for every host.
pub struct HttpServer {
    port: u16,
    state: Arc<State>,
}

#[derive(Default)]
pub struct Options {
    /// What a request has to send as its user and password.
    pub login: Option<(&'static str, &'static str)>,
    /// What a push has to send in its place. The other one is refused with status 403.
    pub push_login: Option<(&'static str, &'static str)>,
    /// Whether the refs are shown even to a push without the right to it.
    pub denies_late: bool,
    /// Whether anybody can see the refs without the user and password.
    pub shows_refs: bool,
    /// Whether the server closes a connection without a warning after a request
    /// that lacks the user and password.
    pub hangs_up: bool,
    /// Whether to know nothing of version 2 of the protocol.
    pub is_old: bool,
    /// What to encrypt the connections with.
    pub tls: Option<Arc<ServerConfig>>,
    /// Whether a connection serves more than one request.
    pub keeps_open: bool,
    /// What every request that is allowed gets in place of an answer.
    pub refusal: Option<Refusal>,
    /// What goes before the path that `/moved/` redirects to, such as the address
    /// of another server.
    pub new_address: String,
}

#[derive(Clone, Copy)]
pub struct Refusal {
    pub status: &'static str,
    pub content_type: &'static str,
    pub body: &'static str,
}

struct State {
    directory: PathBuf,
    options: Options,
    login: Mutex<Option<(&'static str, &'static str)>>,
    connections: AtomicUsize,
    requests: Mutex<Vec<Request>>,
}

#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub target: String,
    /// The headers, whose names are in lower case.
    pub headers: BTreeMap<String, String>,
}

impl HttpServer {
    pub fn start(directory: &Path) -> Self {
        Self::with_options(directory, Options::default())
    }

    pub fn with_options(directory: &Path, options: Options) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind to a free port");
        let port = listener.local_addr().expect("the port").port();
        let state = Arc::new(State {
            directory: directory.to_owned(),
            login: Mutex::new(options.login),
            options,
            connections: AtomicUsize::new(0),
            requests: Mutex::default(),
        });
        let shared = Arc::clone(&state);
        // The thread waits for connections until the tests are over.
        thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                let state = Arc::clone(&shared);
                // A client that hangs up is what some of the tests are about.
                thread::spawn(move || state.accept(connection).ok());
            }
        });
        Self { port, state }
    }

    pub fn url(&self, repository: &str) -> String {
        let scheme = match &self.state.options.tls {
            Some(_) => "https",
            None => "http",
        };
        format!("{scheme}://{}/{repository}", self.address())
    }

    pub fn address(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    /// Take another user and password from now on.
    pub fn change_login(&self, login: (&'static str, &'static str)) {
        *self.state.login.lock().expect("no panic") = Some(login);
    }

    /// How many connections were opened so far.
    pub fn connections(&self) -> usize {
        self.state.connections.load(Ordering::SeqCst)
    }

    /// What was asked for so far.
    pub fn requests(&self) -> Vec<Request> {
        self.state.requests.lock().expect("no panic").clone()
    }
}

impl State {
    fn accept(&self, mut connection: TcpStream) -> io::Result<()> {
        self.connections.fetch_add(1, Ordering::SeqCst);
        let Some(tls) = &self.options.tls else {
            return self.serve(&mut connection);
        };
        let tls = ServerConnection::new(Arc::clone(tls)).map_err(io::Error::other)?;
        let mut connection = StreamOwned::new(tls, connection);
        self.serve(&mut connection)?;
        connection.conn.send_close_notify();
        connection.flush()
    }

    fn note(&self, request: &Request) {
        let mut requests = self.requests.lock().expect("no panic");
        requests.push(request.clone());
    }

    fn serve(&self, connection: &mut (impl Read + Write)) -> io::Result<()> {
        let mut input = BufReader::new(connection);
        while let Some(request) = Request::read(&mut input)? {
            self.note(&request);
            self.answer(&request, &mut input)?;
            if !self.options.keeps_open {
                break;
            }
        }
        Ok(())
    }

    fn answer(
        &self,
        request: &Request,
        input: &mut BufReader<impl Read + Write>,
    ) -> io::Result<()> {
        if request.target.starts_with("/silent/") {
            thread::sleep(Duration::from_secs(600));
        }
        let body = request.body(input)?;
        let connection = input.get_mut();
        if !self.is_allowed(request) {
            let warning = if self.options.hangs_up {
                ""
            } else {
                "Connection: close\r\n"
            };
            return write!(
                connection,
                "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"test\"\r\n\
                 Content-Length: 0\r\n{warning}\r\n",
            );
        }
        if self.is_denied(request) {
            return write!(
                connection,
                "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain\r\n\
                 Content-Length: 9\r\nConnection: close\r\n\r\nread only",
            );
        }
        if let Some(target) = request.target.strip_prefix("/moved") {
            return write!(
                connection,
                "HTTP/1.1 301 Moved\r\nLocation: {}{target}\r\n\
                 Content-Length: 0\r\nConnection: close\r\n\r\n",
                self.options.new_address,
            );
        }
        if let Some(refusal) = self.options.refusal {
            let Refusal {
                status,
                content_type,
                body,
            } = refusal;
            return write!(
                connection,
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len(),
            );
        }
        self.run_backend(request, &body, connection)
    }

    /// Whether the request is a push by an account that may only fetch.
    fn is_denied(&self, request: &Request) -> bool {
        let Some(login) = self.options.push_login else {
            return false;
        };
        let is_early = request.method == "GET" && self.options.denies_late;
        let is_push = request.target.contains("git-receive-pack") && !is_early;
        is_push && !request.has_login(login)
    }

    fn is_allowed(&self, request: &Request) -> bool {
        let Some(login) = *self.login.lock().expect("no panic") else {
            return true;
        };
        if self.options.shows_refs && request.method == "GET" {
            return true;
        }
        let logins = [Some(login), self.options.push_login];
        logins
            .into_iter()
            .flatten()
            .any(|login| request.has_login(login))
    }

    fn run_backend(
        &self,
        request: &Request,
        body: &[u8],
        connection: impl Write,
    ) -> io::Result<()> {
        let target = match request.target.strip_prefix("http://") {
            Some(target) => target.trim_start_matches(|character| character != '/'),
            None => &request.target,
        };
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let (path, stalls) = match path.strip_prefix("/stalling") {
            Some(path) => (path, true),
            None => (path, false),
        };
        let header = |name: &str| request.headers.get(name).cloned().unwrap_or_default();
        let protocol = if self.options.is_old {
            String::new()
        } else {
            header("git-protocol")
        };
        let mut child = program("git")
            .with_arg("http-backend")
            .with_env("GIT_PROJECT_ROOT", &self.directory)
            .with_env("GIT_HTTP_EXPORT_ALL", "1")
            .with_env("REQUEST_METHOD", &request.method)
            .with_env("PATH_INFO", path)
            .with_env("QUERY_STRING", query)
            .with_env("CONTENT_TYPE", header("content-type"))
            .with_env("CONTENT_LENGTH", body.len().to_string())
            .with_env("HTTP_CONTENT_ENCODING", header("content-encoding"))
            .with_env("GIT_PROTOCOL", protocol)
            // http-backend only lets somebody push who is logged in.
            .with_env("REMOTE_USER", "tester")
            .with_stdin(Stdio::piped())
            .with_stdout(Stdio::piped())
            .with_stderr(Stdio::null())
            .spawn()?;
        let mut stdin = child.stdin.take().expect("a pipe");
        let stdout = child.stdout.take().expect("a pipe");
        let outcome = thread::scope(|scope| {
            // The program closes its input early where it refuses the request.
            scope.spawn(move || stdin.write_all(body).ok());
            reply(
                BufReader::new(stdout),
                connection,
                stalls,
                self.options.keeps_open,
            )
        });
        child.kill().ok();
        child.wait()?;
        outcome
    }
}

fn reply(
    mut output: BufReader<ChildStdout>,
    mut connection: impl Write,
    stalls: bool,
    keeps_open: bool,
) -> io::Result<()> {
    let mut status = "200 OK".to_owned();
    let mut headers = String::new();
    loop {
        let mut line = String::new();
        output.read_line(&mut line)?;
        match line.trim_end() {
            "" => break,
            line => match line.strip_prefix("Status: ") {
                Some(other) => other.clone_into(&mut status),
                None => headers.push_str(&format!("{line}\r\n")),
            },
        }
    }
    let mut body = Vec::new();
    output.read_to_end(&mut body)?;
    let end = match keeps_open {
        true => format!("Content-Length: {}", body.len()),
        false => "Connection: close".to_owned(),
    };
    write!(connection, "HTTP/1.1 {status}\r\n{headers}{end}\r\n\r\n")?;
    if stalls && body.len() > LARGE_ANSWER {
        connection.write_all(&body[..body.len() / 2])?;
        connection.flush()?;
        thread::sleep(Duration::from_secs(600));
    }
    connection.write_all(&body)
}

impl Request {
    fn has_login(&self, (user, password): (&str, &str)) -> bool {
        let expected = format!("Basic {}", encode_base64(&format!("{user}:{password}")));
        self.headers.get("authorization") == Some(&expected)
    }

    fn read(input: &mut impl BufRead) -> io::Result<Option<Self>> {
        let mut first = String::new();
        input.read_line(&mut first)?;
        let mut words = first.split_whitespace();
        let (Some(method), Some(target)) = (words.next(), words.next()) else {
            return Ok(None);
        };
        let mut headers = BTreeMap::new();
        loop {
            let mut line = String::new();
            input.read_line(&mut line)?;
            let Some((name, value)) = line.trim_end().split_once(": ") else {
                break;
            };
            headers.insert(name.to_lowercase(), value.to_owned());
        }
        Ok(Some(Self {
            method: method.to_owned(),
            target: target.to_owned(),
            headers,
        }))
    }

    fn body(&self, input: &mut impl BufRead) -> io::Result<Vec<u8>> {
        let mut body = Vec::new();
        if let Some(length) = self.headers.get("content-length") {
            let length = length.parse().map_err(io::Error::other)?;
            input.take(length).read_to_end(&mut body)?;
        } else if self.headers.contains_key("transfer-encoding") {
            loop {
                let mut length = String::new();
                input.read_line(&mut length)?;
                let length = u64::from_str_radix(length.trim(), 16).map_err(io::Error::other)?;
                input.by_ref().take(length).read_to_end(&mut body)?;
                input.read_line(&mut String::new())?;
                if length == 0 {
                    break;
                }
            }
        }
        Ok(body)
    }
}

/// The encoding that `Basic` authentication uses, written anew so that the client
/// is not compared with itself.
pub fn encode_base64(text: &str) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let encode = |chunk: &[u8]| {
        let bytes = [0, 1, 2].map(|index| chunk.get(index).copied().unwrap_or(0));
        let bits = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        [18, 12, 6, 0]
            .into_iter()
            .enumerate()
            .map(|(index, shift)| match index > chunk.len() {
                true => '=',
                false => char::from(DIGITS[(bits >> shift) as usize & 63]),
            })
            .collect::<String>()
    };
    text.as_bytes().chunks(3).map(encode).collect()
}
