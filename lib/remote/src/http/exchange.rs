use super::{
    connector::Network,
    redirect::{self, RequestUrl},
    settings::{FollowRedirects, Settings},
};
use crate::{
    RemoteError, RemoteResult, RemoteUrl, Session,
    credentials::{Credential, Offer, Passwords},
    session::FailureSlot,
    socket::Attributed,
};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use gix::ThreadSafeRepository;
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use ureq::{
    Agent, AsSendBody, Body, SendBody,
    http::{
        Method, Request, Response, StatusCode,
        header::{self, HeaderValue},
    },
    unversioned::transport::{ConnectProxyConnector, Connector, RustlsConnector, SocksConnector},
};

const MOST_REDIRECTS: usize = 10;

/// How much of an error page is shown.
const MOST_ERROR_TEXT: u64 = 4096;

const EMPTY_MESSAGE: &[u8] = b"0000";

pub(super) type Headers = [(String, String)];

/// Sends requests to one server, with whatever password it turns out to need.
pub(super) struct Exchange {
    agent: Agent,
    settings: Settings,
    session: Session,
    failures: FailureSlot,
    repository: ThreadSafeRepository,
    /// The repository that the requests are for, with the user that the URL names.
    target: RemoteUrl,
    /// The same as a server that moved the repository says it.
    redirected: Option<String>,
    /// How to get into the server of `target`, if it asks for a password.
    login: Option<Login>,
    /// How to get into the servers that redirected to `target`, if they ask for a
    /// password.
    left_behind: Vec<Login>,
}

/// The password that a server gets to see.
struct Login {
    passwords: Passwords,
    offer: Offer,
    is_accepted: bool,
}

impl Login {
    /// Keep the password, which has led to an answer.
    fn accept(&mut self, session: &Session) -> RemoteResult<()> {
        if !self.is_accepted {
            self.passwords.accept(session, self.offer.clone())?;
            self.is_accepted = true;
        }
        Ok(())
    }
}

/// A successful response.
pub(super) struct Answer {
    pub head: Vec<u8>,
    pub body: Box<dyn BufRead + Send>,
}

impl Exchange {
    pub(super) fn new(
        repository: &gix::Repository,
        url: &RemoteUrl,
        session: &Session,
        failures: &FailureSlot,
    ) -> RemoteResult<Self> {
        let settings = Settings::new(repository, &session.environment, url)?;
        let network = Network {
            cancel: session.cancel.clone(),
            failures: failures.clone(),
        };
        let connector =
            ().chain(SocksConnector::default())
                .chain(ConnectProxyConnector::default())
                .chain(network.clone())
                .chain(RustlsConnector::default());
        Ok(Self {
            agent: Agent::with_parts(settings.config.clone(), connector, network),
            settings,
            session: session.clone(),
            failures: failures.clone(),
            repository: repository.clone().into_sync(),
            target: url.clone(),
            redirected: None,
            login: None,
            left_behind: Vec::new(),
        })
    }

    pub(super) fn redirected_base_url(&self) -> Option<String> {
        self.redirected.clone()
    }

    /// Follow the server where it says that the repository has moved.
    pub(super) fn get(&mut self, url: RequestUrl<'_>, headers: &Headers) -> RemoteResult<Answer> {
        let mut address = url.whole.to_owned();
        for _ in 0..MOST_REDIRECTS {
            let response = self.request(&Method::GET, &address, headers, ())?;
            let Some(location) = self.redirect_location(&response) else {
                return self.finish(&address, response);
            };
            address = redirect::target(&address, &location)?;
            self.move_to(url.base_after(&address)?)?;
        }
        Err(RemoteError::Redirect {
            url: RemoteUrl::parse(url.whole)?.to_string(),
            target: address,
            reason: "there are too many redirects",
        })
    }

    pub(super) fn post(
        &mut self,
        url: &str,
        headers: &Headers,
        body: &[u8],
    ) -> RemoteResult<Answer> {
        let response = self.request(&Method::POST, url, headers, body)?;
        self.finish(url, response)
    }

    /// A request whose body is too long to be kept, and so can be sent once. An
    /// empty message goes ahead of it to find out which password the server takes for it.
    pub(super) fn streaming_post(
        &mut self,
        url: &str,
        headers: &Headers,
    ) -> RemoteResult<StreamingPost> {
        self.post(url, headers, EMPTY_MESSAGE)?;
        Ok(StreamingPost {
            agent: self.agent.clone(),
            failures: self.failures.clone(),
            request: self.prepare(&Method::POST, url, headers)?,
            url: url.to_owned(),
        })
    }

    fn redirect_location(&self, response: &Response<Body>) -> Option<String> {
        let may_follow = self.settings.follow_redirects == FollowRedirects::Initial;
        (may_follow && response.status().is_redirection())
            .then(|| response.headers().get(header::LOCATION))
            .flatten()
            .map(HeaderValue::to_str)
            .and_then(Result::ok)
            .map(str::to_owned)
    }

    /// Talk to the repository at `base` from now on. Another server sees neither
    /// the password nor the extra headers that were meant for this one.
    fn move_to(&mut self, base: String) -> RemoteResult<()> {
        let target = RemoteUrl::parse(&base)?;
        if target.origin() != self.target.origin() {
            self.left_behind.extend(self.login.take());
            self.settings.extra_headers.clear();
            self.target = target;
        }
        self.redirected = Some(base);
        Ok(())
    }

    /// Send a request with one password after another until the server asks for no
    /// other.
    fn request(
        &mut self,
        method: &Method,
        url: &str,
        headers: &Headers,
        body: impl AsSendBody + Copy,
    ) -> RemoteResult<Response<Body>> {
        loop {
            self.session.check_cancelled()?;
            let request = self.prepare(method, url, headers)?;
            let outcome = self.agent.run(request.map(|()| body));
            let response = outcome.map_err(|error| explain(&self.failures, url, error))?;
            match response.status() {
                StatusCode::UNAUTHORIZED => self.next_offer()?,
                StatusCode::FORBIDDEN if self.ask_for_another()? => {}
                _ => return Ok(response),
            }
        }
    }

    /// The answer in a response, and keep the passwords that led to it. A failure
    /// says nothing about them.
    fn finish(&mut self, url: &str, response: Response<Body>) -> RemoteResult<Answer> {
        let answer = answer(&self.failures, url, response)?;
        for login in self.left_behind.iter_mut().chain(&mut self.login) {
            login.accept(&self.session)?;
        }
        Ok(answer)
    }

    /// Ask the user for another password if the server does not allow the account of this one
    /// to do what is asked of it. Returns whether there is one.
    ///
    /// The old password stays where it is kept, because it may be right for everything else.
    fn ask_for_another(&mut self) -> RemoteResult<bool> {
        let Some(login) = &mut self.login else {
            return Ok(false);
        };
        let another = login.passwords.after_denial(&self.session, &login.offer)?;
        let is_another = another.is_some();
        if let Some(offer) = another {
            login.offer = offer;
            login.is_accepted = false;
        }
        Ok(is_another)
    }

    fn next_offer(&mut self) -> RemoteResult<()> {
        let mut passwords = match self.login.take() {
            Some(Login {
                mut passwords,
                offer,
                ..
            }) => {
                passwords.refuse(&self.session, offer)?;
                passwords
            }
            None => Passwords::new(
                &self.repository.to_thread_local(),
                &self.session.environment,
                self.target.clone(),
            )?,
        };
        self.login = Some(Login {
            offer: passwords.next(&self.session)?,
            passwords,
            is_accepted: false,
        });
        Ok(())
    }

    fn prepare(&self, method: &Method, url: &str, headers: &Headers) -> RemoteResult<Request<()>> {
        let mut request = Request::builder().method(method).uri(url);
        for (name, value) in headers.iter().chain(&self.settings.extra_headers) {
            request = request.header(name, value);
        }
        if let Some(login) = &self.login {
            request = request.header(header::AUTHORIZATION, basic(&login.offer.credential));
        }
        request.body(()).map_err(|error| RemoteError::InvalidUrl {
            url: RemoteUrl::parse(url)
                .map(|url| url.to_string())
                .unwrap_or_default(),
            reason: error.to_string(),
        })
    }
}

/// A request that is ready but for its body.
pub(super) struct StreamingPost {
    agent: Agent,
    failures: FailureSlot,
    request: Request<()>,
    url: String,
}

impl StreamingPost {
    pub(super) fn send(self, body: impl Read + 'static) -> RemoteResult<Answer> {
        let body = SendBody::from_owned_reader(body);
        let response = self
            .agent
            .run(self.request.map(|()| body))
            .map_err(|error| explain(&self.failures, &self.url, error))?;
        answer(&self.failures, &self.url, response)
    }
}

fn basic(credential: &Credential) -> String {
    let Credential { user, password } = credential;
    format!(
        "Basic {}",
        BASE64.encode(format!("{user}:{}", password.expose())),
    )
}

/// The response, unless it reports an error.
fn answer(failures: &FailureSlot, url: &str, response: Response<Body>) -> RemoteResult<Answer> {
    let status = response.status();
    if !status.is_success() {
        return Err(refusal(url, response));
    }
    // The URL of a web page, such as that of the owner of repositories.
    if has_type(&response, "text/html") {
        let url = repository_of(url);
        return Err(RemoteError::RepositoryNotFound { url });
    }
    let mut head = Vec::new();
    for (name, value) in response.headers() {
        head.extend_from_slice(name.as_str().as_bytes());
        head.extend_from_slice(b": ");
        head.extend_from_slice(value.as_bytes());
        head.push(b'\n');
    }
    Ok(Answer {
        head,
        body: Box::new(BufReader::new(Attributed {
            stream: response.into_body().into_reader(),
            address: RemoteUrl::parse(url)?.address(),
            failures: failures.clone(),
        })),
    })
}

fn refusal(url: &str, response: Response<Body>) -> RemoteError {
    let status = response.status();
    let url = repository_of(url);
    match status {
        StatusCode::NOT_FOUND | StatusCode::GONE => RemoteError::RepositoryNotFound { url },
        _ => match (plain_text(response), status) {
            (Some(message), _) => RemoteError::Server { message },
            (None, StatusCode::FORBIDDEN) => RemoteError::AccessDenied { url },
            (None, _) => RemoteError::HttpStatus {
                url,
                status: status.as_u16(),
            },
        },
    }
}

/// The repository that a request was for.
fn repository_of(url: &str) -> String {
    ["/info/refs", "/git-upload-pack", "/git-receive-pack"]
        .into_iter()
        .find_map(|suffix| url.split_once(suffix).map(|(base, _)| base))
        .unwrap_or(url)
        .to_owned()
}

/// What a server explains in words, rather than as a web page.
fn plain_text(response: Response<Body>) -> Option<String> {
    if !has_type(&response, "text/plain") {
        return None;
    }
    let mut text = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MOST_ERROR_TEXT)
        .read_to_end(&mut text)
        .ok()?;
    let text = String::from_utf8_lossy(&text).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn has_type(response: &Response<Body>, content_type: &str) -> bool {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(HeaderValue::as_bytes)
        .is_some_and(|value| value.starts_with(content_type.as_bytes()))
}

/// What went wrong with a request: what the connector recorded, or else what the
/// HTTP library says.
fn explain(failures: &FailureSlot, url: &str, error: ureq::Error) -> RemoteError {
    if let Some(recorded) = failures.take() {
        return recorded;
    }
    let address = match RemoteUrl::parse(url) {
        Ok(url) => url.address(),
        Err(error) => return error,
    };
    match error {
        ureq::Error::Io(error) if error.kind() == ErrorKind::TimedOut => RemoteError::TimedOut {
            address: address.to_string(),
        },
        ureq::Error::Io(source) => {
            let tls = source
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<rustls::Error>());
            match tls {
                Some(rustls::Error::InvalidCertificate(_)) => RemoteError::Certificate {
                    host: address.host,
                    reason: source.to_string(),
                },
                _ => RemoteError::Connection {
                    address: address.to_string(),
                    source,
                },
            }
        }
        other => RemoteError::Connection {
            address: address.to_string(),
            source: io::Error::other(other),
        },
    }
}

#[cfg(test)]
mod tests;
