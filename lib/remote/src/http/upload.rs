use super::{
    exchange::{Answer, Exchange},
    response::Part,
};
use crate::{RemoteError, RemoteResult, session::FailureSlot};
use gix::utils::io::pipe;
use std::{
    io::{self, BufRead, Cursor, Write},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, channel},
    },
    thread,
};

/// The longest body that is kept in memory, so that its length can be announced
/// and it can be sent again with a password. git has the same limit.
const MOST_BUFFERED: usize = 1 << 20;

/// How many writes wait for the connection to take them.
const WAITING_WRITES: usize = 8;

/// A request that is being written.
pub(super) struct Upload {
    exchange: Arc<Mutex<Exchange>>,
    failures: FailureSlot,
    url: String,
    headers: Vec<(String, String)>,
    state: State,
}

enum State {
    Buffering(Vec<u8>),
    Streaming {
        body: pipe::Writer,
        answer: Receiver<RemoteResult<Answer>>,
    },
    Answered(Answer),
    Finished,
}

impl Upload {
    pub(super) fn new(
        exchange: Arc<Mutex<Exchange>>,
        failures: FailureSlot,
        url: String,
        headers: Vec<(String, String)>,
    ) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            exchange,
            failures,
            url,
            headers,
            state: State::Buffering(Vec::new()),
        }))
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if let State::Buffering(buffer) = &mut self.state {
            buffer.extend_from_slice(bytes);
            if buffer.len() <= MOST_BUFFERED {
                return Ok(());
            }
            let buffered = std::mem::take(buffer);
            self.start_streaming()?;
            return self.stream(&buffered);
        }
        self.stream(bytes)
    }

    fn start_streaming(&mut self) -> io::Result<()> {
        let request = self
            .exchange
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .streaming_post(&self.url, &self.headers)
            .map_err(|error| self.failures.record(error))?;
        let (body, reader) = pipe::unidirectional(WAITING_WRITES);
        let (sender, answer) = channel();
        thread::Builder::new()
            .name("gitgrs-remote-upload".to_owned())
            .spawn(move || {
                // Nobody waits for the answer of a cancelled operation.
                let _ = sender.send(request.send(reader));
            })?;
        self.state = State::Streaming { body, answer };
        Ok(())
    }

    fn stream(&mut self, bytes: &[u8]) -> io::Result<()> {
        let State::Streaming { body, .. } = &mut self.state else {
            return Err(io::Error::other("the request was sent already"));
        };
        let written = body.write_all(bytes);
        if written.is_ok() {
            return Ok(());
        }
        // The server answered before it had read everything, which it does to
        // refuse.
        self.finish()?;
        written
    }

    /// Send what is left and wait for the answer.
    fn finish(&mut self) -> io::Result<()> {
        let answer = match std::mem::replace(&mut self.state, State::Finished) {
            State::Buffering(body) => self
                .exchange
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .post(&self.url, &self.headers, &body),
            State::Streaming { body, answer } => {
                drop(body);
                answer.recv().unwrap_or_else(|_| {
                    Err(RemoteError::Protocol {
                        reason: "the upload ended without an answer".to_owned(),
                    })
                })
            }
            State::Answered(answer) => Ok(answer),
            State::Finished => return Err(io::Error::other("the answer was read already")),
        };
        self.state = State::Answered(answer.map_err(|error| self.failures.record(error))?);
        Ok(())
    }

    fn answer(&mut self) -> io::Result<&mut Answer> {
        if !matches!(self.state, State::Answered(_)) {
            self.finish()?;
        }
        match &mut self.state {
            State::Answered(answer) => Ok(answer),
            _ => Err(io::Error::other("the request has failed")),
        }
    }
}

/// The head of the response to `upload`.
pub(super) fn head(upload: Arc<Mutex<Upload>>) -> Part {
    Part::pending(move || {
        let mut upload = upload.lock().unwrap_or_else(PoisonError::into_inner);
        let head = std::mem::take(&mut upload.answer()?.head);
        Ok(Box::new(Cursor::new(head)))
    })
}

/// The body of the response to `upload`.
pub(super) fn body(upload: Arc<Mutex<Upload>>) -> Part {
    Part::pending(move || {
        let mut upload = upload.lock().unwrap_or_else(PoisonError::into_inner);
        let nothing: Box<dyn BufRead + Send> = Box::new(io::empty());
        Ok(std::mem::replace(&mut upload.answer()?.body, nothing))
    })
}

/// What the body of the request is written to.
pub(super) struct UploadWriter(pub Arc<Mutex<Upload>>);

impl Write for UploadWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(bytes)
            .map(|()| bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
