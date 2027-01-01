//! Repositories behind `http://` and `https://`.

use crate::{RemoteError, RemoteResult, RemoteUrl, Session, session::FailureSlot};
use exchange::{Answer, Exchange};
use gix_transport::{
    Protocol,
    client::blocking_io::{
        Transport,
        http::{self as library, GetResponse, PostBodyDataKind, PostResponse},
    },
};
use redirect::RequestUrl;
use response::Part;
use std::{
    io::Cursor,
    sync::{Arc, Mutex, PoisonError},
};
use upload::{Upload, UploadWriter};

mod connector;
mod exchange;
mod redirect;
mod response;
mod settings;
mod upload;

/// What the protocol library sends its requests through.
struct Client {
    exchange: Arc<Mutex<Exchange>>,
    failures: FailureSlot,
}

/// Prepare a connection. Nothing is sent before the first request.
pub(crate) fn connect(
    repository: &gix::Repository,
    url: &RemoteUrl,
    version: Protocol,
    session: &Session,
    failures: &FailureSlot,
) -> RemoteResult<Box<dyn Transport>> {
    let exchange = Exchange::new(repository, url, session, failures)?;
    let client = Client {
        exchange: Arc::new(Mutex::new(exchange)),
        failures: failures.clone(),
    };
    let base = url.anonymous().inner().clone();
    Ok(Box::new(library::Transport::new_http(
        client, base, version, false,
    )))
}

impl Client {
    fn failed(&self, error: RemoteError) -> gix::Error {
        gix::Error::from_error(self.failures.record(error))
    }
}

impl library::Http for Client {
    type Headers = Part;
    type PostBody = UploadWriter;
    type ResponseBody = Part;

    fn get(
        &mut self,
        url: &str,
        base_url: &str,
        headers: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> gix::Result<GetResponse<Part, Part>> {
        let headers = owned_headers(headers);
        let url = RequestUrl {
            whole: url,
            base: base_url,
        };
        let Answer { head, body } = self
            .exchange
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(url, &headers)
            .map_err(|error| self.failed(error))?;
        Ok(GetResponse {
            headers: Part::ready(Cursor::new(head)),
            body: Part::Ready(body),
        })
    }

    fn post(
        &mut self,
        url: &str,
        _: &str,
        headers: impl IntoIterator<Item = impl AsRef<str>>,
        _: PostBodyDataKind,
    ) -> gix::Result<PostResponse<Part, Part, UploadWriter>> {
        let upload = Upload::new(
            Arc::clone(&self.exchange),
            self.failures.clone(),
            url.to_owned(),
            owned_headers(headers),
        );
        Ok(PostResponse {
            post_body: UploadWriter(Arc::clone(&upload)),
            headers: upload::head(Arc::clone(&upload)),
            body: upload::body(upload),
        })
    }

    fn configure(&mut self, _: &dyn std::any::Any) -> gix::Result<()> {
        Ok(())
    }

    fn redirected_base_url(&self) -> Option<String> {
        self.exchange
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .redirected_base_url()
    }
}

/// The headers that the library asks for, without its own name for itself.
fn owned_headers(headers: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<(String, String)> {
    headers
        .into_iter()
        .filter_map(|header| {
            let (name, value) = header.as_ref().split_once(':')?;
            (!name.eq_ignore_ascii_case("user-agent"))
                .then(|| (name.to_owned(), value.trim().to_owned()))
        })
        .collect()
}
