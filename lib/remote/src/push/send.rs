use super::{
    advertisement::Advertisement,
    plan::{Plan, Planned},
    report_status::{Report, parse_packet_lines},
};
use crate::{
    RemoteError, RemoteResult, Session, objects::missing_objects, pack::write_pack,
    session::FailureSlot,
};
use gix::{
    Repository,
    bstr::{BStr, BString, ByteSlice},
};
use gix_transport::{
    client::{
        MessageKind, WriteMode,
        blocking_io::{ExtendedBufRead, Transport},
    },
    packetline::PacketLineRef,
};
use std::io::{self, Write};

/// What goes to the server once the plan is made.
pub(super) struct Request<'a> {
    pub repository: &'a Repository,
    pub plan: &'a Plan,
    pub advertisement: &'a Advertisement,
    pub atomic: bool,
}

pub(super) struct Response {
    pub report: Report,
    pub messages: BString,
}

impl Request<'_> {
    pub(super) fn send(
        &self,
        transport: &mut dyn Transport,
        failures: &FailureSlot,
        session: &Session,
    ) -> RemoteResult<Response> {
        let capabilities = self.capabilities()?;
        let mut request = transport
            .request(WriteMode::Binary, MessageKind::Flush, false)
            .map_err(|error| failures.explain(session, error.into()))?;
        let commands = self.write_commands(&capabilities, &mut request);
        let (output, input) = request.into_parts();
        let mut output = Output {
            inner: output,
            is_broken: commands.is_err(),
        };
        let sent = commands
            .map_err(gix::Error::from_error)
            .map_err(RemoteError::from)
            .and_then(|()| self.write_objects(&mut output, session));
        let is_broken = output.is_broken;
        drop(output);
        // A server that refuses a push while it is being sent hangs up, and may
        // have said why.
        if sent.is_ok() || is_broken {
            let mut messages = BString::default();
            let report = self.read_report(input, &mut messages);
            return match (sent, report) {
                (_, Ok(report)) => Ok(Response { report, messages }),
                (_, Err(said @ RemoteError::Server { .. })) => Err(said),
                (Ok(()), Err(error)) | (Err(error), Err(_)) => Err(after_messages(
                    messages.as_bstr(),
                    failures.prefer(session, error),
                )),
            };
        }
        sent.map_err(|error| failures.prefer(session, error))?;
        Err(RemoteError::Cancelled)
    }

    /// What of the server's abilities this push makes use of.
    fn capabilities(&self) -> RemoteResult<String> {
        let missing = [
            ("report-status", "it does not report what becomes of a push"),
            ("atomic", "it cannot update either all refs or none"),
        ]
        .into_iter()
        .filter(|(name, _)| self.atomic || *name != "atomic")
        .find(|(name, _)| !self.advertisement.supports(name));
        if let Some((_, reason)) = missing {
            return Err(RemoteError::Protocol {
                reason: reason.to_owned(),
            });
        }
        let used = ["report-status", "side-band-64k", "ofs-delta", "atomic"]
            .into_iter()
            .filter(|name| self.advertisement.supports(name))
            .filter(|name| self.atomic || *name != "atomic");
        let mut capabilities = used.collect::<Vec<_>>().join(" ");
        if self.advertisement.supports("object-format") {
            let hash = self.repository.object_hash();
            capabilities.push_str(&format!(" object-format={hash}"));
        }
        if self.advertisement.supports("agent") {
            capabilities.push_str(concat!(" agent=gitgrs/", env!("CARGO_PKG_VERSION")));
        }
        Ok(capabilities)
    }

    fn write_commands(&self, capabilities: &str, output: &mut impl Write) -> io::Result<()> {
        let hash = self.repository.object_hash();
        let mut capabilities = Some(capabilities);
        for Planned { command, .. } in self.plan.commands() {
            let mut line = BString::from(format!(
                "{} {} ",
                command.old_id(hash),
                command.new_id(hash),
            ));
            line.extend_from_slice(command.name.as_bstr());
            if let Some(capabilities) = capabilities.take() {
                line.push(0);
                line.extend_from_slice(capabilities.as_bytes());
            }
            // Each call makes a line.
            output.write_all(&line)?;
        }
        Ok(())
    }

    /// End the commands, and send what the server lacks for them.
    fn write_objects(&self, output: &mut impl Write, session: &Session) -> RemoteResult<()> {
        let io_error = |error| RemoteError::from(gix::Error::from_error(error));
        output.write_all(b"0000").map_err(io_error)?;
        let wanted = self
            .plan
            .commands()
            .filter_map(|planned| planned.command.new)
            .collect::<Vec<_>>();
        if !wanted.is_empty() {
            let known = self.advertisement.known_objects();
            let missing = missing_objects(self.repository, &wanted, &known, session)?;
            write_pack(self.repository, missing, &mut *output, session)?;
        }
        output.flush().map_err(io_error)
    }

    /// Read the answer, and add what the server says along with it to `messages`.
    fn read_report(
        &self,
        mut input: impl ReadLines,
        messages: &mut BString,
    ) -> RemoteResult<Report> {
        if self.advertisement.supports("side-band-64k") {
            let mut bands = Bands {
                data: Vec::new(),
                messages,
            };
            while let Some(line) = input.next_line()? {
                bands.add(&line)?;
            }
            return Report::parse(parse_packet_lines(&bands.data)?);
        }
        let mut lines = Vec::new();
        while let Some(line) = input.next_line()? {
            lines.push(line);
        }
        Report::parse(lines.iter().map(|line| line.as_bstr()))
    }
}

/// An error along with what the server said before it, which may be the reason.
fn after_messages(messages: &BStr, error: RemoteError) -> RemoteError {
    let messages = messages.to_str_lossy();
    let messages = messages.trim();
    if messages.is_empty() || matches!(error, RemoteError::Cancelled) {
        return error;
    }
    RemoteError::Server {
        message: format!("{messages}\n{error}"),
    }
}

/// Notes whether it is the connection that failed.
struct Output<Inner> {
    inner: Inner,
    is_broken: bool,
}

impl<Inner: Write> Write for Output<Inner> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(bytes);
        self.is_broken |= written.is_err();
        written
    }

    fn flush(&mut self) -> io::Result<()> {
        let flushed = self.inner.flush();
        self.is_broken |= flushed.is_err();
        flushed
    }
}

/// The streams that one connection is divided into.
struct Bands<'a> {
    data: Vec<u8>,
    messages: &'a mut BString,
}

impl Bands<'_> {
    fn add(&mut self, line: &[u8]) -> RemoteResult<()> {
        match line.split_first() {
            Some((1, data)) => self.data.extend_from_slice(data),
            Some((2, text)) => self.messages.extend_from_slice(text),
            Some((3, text)) => {
                self.messages.extend_from_slice(text);
                return Err(RemoteError::Server {
                    message: self.messages.to_string(),
                });
            }
            _ => {
                return Err(RemoteError::Protocol {
                    reason: "its answer is not divided into bands".to_owned(),
                });
            }
        }
        Ok(())
    }
}

/// The lines of an answer until the server ends it.
trait ReadLines {
    fn next_line(&mut self) -> RemoteResult<Option<Vec<u8>>>;
}

impl<'a> ReadLines for Box<dyn ExtendedBufRead<'a> + Unpin + 'a> {
    fn next_line(&mut self) -> RemoteResult<Option<Vec<u8>>> {
        let Some(line) = self.readline() else {
            return Ok(None);
        };
        let line =
            line.map_err(gix::Error::from_error)?
                .map_err(|error| RemoteError::Protocol {
                    reason: error.to_string(),
                })?;
        match line {
            PacketLineRef::Data(data) => Ok(Some(data.to_vec())),
            _ => Ok(None),
        }
    }
}
