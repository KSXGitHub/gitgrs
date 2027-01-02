use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

/// An HTTP server on this machine, for what would otherwise be asked on the internet.
pub struct WebServer {
    address: String,
    requests: Arc<Mutex<Vec<WebRequest>>>,
}

/// What somebody asked a [`WebServer`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WebRequest {
    /// The method and the path, such as `GET /index.html`.
    pub line: String,
    /// The headers, in small letters.
    pub headers: Vec<String>,
    pub body: String,
}

/// What a [`WebServer`] says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WebAnswer {
    pub status: u16,
    /// Such as `Location: /`.
    pub headers: Vec<String>,
    pub body: String,
}

impl WebAnswer {
    #[must_use]
    pub fn new(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.into(),
        }
    }

    #[must_use]
    pub fn with_header(mut self, header: impl Into<String>) -> Self {
        self.headers.push(header.into());
        self
    }
}

impl WebServer {
    /// Answer every request in this way until the test ends.
    ///
    /// # Panics
    ///
    /// If the system has no port for it.
    pub fn start(answer: impl Fn(&WebRequest) -> WebAnswer + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("listen");
        let address = listener.local_addr().expect("name the server").to_string();
        let requests = Arc::<Mutex<Vec<WebRequest>>>::default();
        let seen = Arc::clone(&requests);
        let serve = move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let Some(request) = read_request(&stream) else {
                    continue;
                };
                seen.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(request.clone());
                write_answer(&stream, &answer(&request));
            }
        };
        thread::Builder::new()
            .spawn(serve)
            .expect("start the server");
        Self { address, requests }
    }

    /// The host and the port.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Everything that was asked so far.
    #[must_use]
    pub fn requests(&self) -> Vec<WebRequest> {
        let requests = self.requests.lock();
        requests.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

fn read_request(stream: &TcpStream) -> Option<WebRequest> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let line = line.trim_end().strip_suffix(" HTTP/1.1")?.to_owned();
    let mut headers = Vec::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        match header.trim_end() {
            "" => break,
            header => headers.push(header.to_lowercase()),
        }
    }
    let mut lengths = headers
        .iter()
        .filter_map(|header| header.strip_prefix("content-length: "));
    let length = lengths.next().map(str::parse).and_then(Result::ok);
    let mut body = String::new();
    let mut reader = reader.take(length.unwrap_or_default());
    reader.read_to_string(&mut body).ok()?;
    Some(WebRequest {
        line,
        headers,
        body,
    })
}

fn write_answer(mut stream: &TcpStream, answer: &WebAnswer) {
    let WebAnswer {
        status,
        headers,
        body,
    } = answer;
    let headers: String = headers
        .iter()
        .map(|header| format!("{header}\r\n"))
        .collect();
    let length = body.len();
    let text = format!(
        "HTTP/1.1 {status} Status\r\nContent-Length: {length}\r\nConnection: close\r\n{headers}\r\n{body}",
    );
    // Whoever asked may be gone.
    drop(stream.write_all(text.as_bytes()));
}
