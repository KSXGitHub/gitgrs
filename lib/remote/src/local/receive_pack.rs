use super::tips;
use crate::{
    HookCall, HookRunner, RemoteError, RemoteResult, Session,
    hook::{self, HookOutcome},
    objects::{Selection, missing_objects},
    packet::{BandWriter, closed, end_message, read_message, write_line},
    push::Command,
};
use gitgrs_git::RefName;
use gix::{
    ObjectId, Repository,
    bstr::{BStr, BString, ByteSlice},
    hash::Kind,
    progress::Discard,
};
use gix_pack::{Bundle, bundle::write::Options};
use gix_transport::packetline::{Channel, PacketLineRef, blocking_io::StreamingPeekableIter};
use std::{
    fs,
    io::{self, BufReader, Read, Write},
    path::PathBuf,
    slice,
    sync::Arc,
};

mod rules;
mod update;

const CAPABILITIES: &str = concat!(
    "report-status side-band-64k delete-refs ofs-delta atomic agent=gitgrs/",
    env!("CARGO_PKG_VERSION"),
);

/// The server side of a push.
pub(super) struct ReceivePack {
    pub session: Session,
    pub hooks: Option<Arc<dyn HookRunner>>,
}

/// A command and why it is refused, if it is.
struct Received {
    command: Command,
    refusal: Option<String>,
}

/// What the client wants to have done.
struct Request {
    commands: Vec<Received>,
    is_atomic: bool,
}

impl ReceivePack {
    /// Carry out one push, unless the client leaves without any command.
    pub(super) fn serve(
        &self,
        mut repository: Repository,
        input: impl Read,
        output: &mut impl Write,
    ) -> RemoteResult<()> {
        repository.committer_or_set_generic_fallback()?;
        advertise(&repository, output)?;
        let mut lines = StreamingPeekableIter::new(input, &[PacketLineRef::Flush], false);
        let Some(lines_of_request) = read_message(&mut lines)? else {
            return Ok(());
        };
        let mut request = Request::parse(&lines_of_request)?;
        let known = tips(&repository)?;
        let unpacked = if request.brings_objects() {
            self.unpack(&repository, lines.into_inner())
        } else {
            Ok(None)
        };
        self.session.check_cancelled()?;
        let answer = match &unpacked {
            Ok(_) => {
                self.check_connected(&repository, &mut request, &known)?;
                self.update_refs(&repository, &mut request, output)?;
                "unpack ok".to_owned()
            }
            Err(error) => {
                request.refuse_all("unpacker error");
                format!("unpack {error}").replace('\n', " ")
            }
        };
        // This removes the keep file, which has to be gone once the client has the report.
        drop(unpacked);
        report(&answer, &request, output)
    }

    /// Store the objects, and return the file that keeps them from being removed.
    fn unpack(&self, repository: &Repository, input: impl Read) -> RemoteResult<Option<KeepFile>> {
        let directory = repository.objects.store_ref().path().join("pack");
        fs::create_dir_all(&directory).map_err(|source| RemoteError::File {
            path: directory.clone(),
            source,
        })?;
        let outcome = Bundle::write_to_directory(
            &mut BufReader::new(input),
            Some(&directory),
            &mut Discard,
            self.session.cancel.flag(),
            None::<gix::odb::Handle>,
            repository.object_hash(),
            Options::default(),
        )?;
        Ok(outcome.keep_path.map(KeepFile))
    }

    /// Refuse the commands that would leave a ref without all of its objects.
    fn check_connected(
        &self,
        repository: &Repository,
        request: &mut Request,
        known: &[ObjectId],
    ) -> RemoteResult<()> {
        for received in &mut request.commands {
            let Some(new) = received.command.new else {
                continue;
            };
            self.session.check_cancelled()?;
            let is_connected = missing_objects(repository, &[new], known, &self.session)
                .map(Selection::into_ids)
                .is_ok_and(|mut ids| ids.all(|id| repository.has_object(id)));
            if !is_connected {
                received.refusal = Some("missing necessary objects".to_owned());
            }
        }
        Ok(())
    }

    fn update_refs(
        &self,
        repository: &Repository,
        request: &mut Request,
        output: &mut impl Write,
    ) -> RemoteResult<()> {
        let hash = repository.object_hash();
        let mut hooks = ReceiveHooks {
            runner: self.hooks.as_deref(),
            repository,
            output,
        };
        if !hooks.run("pre-receive", Vec::new(), request.lines(hash))? {
            request.refuse_all("pre-receive hook declined");
        }
        for received in request.accepted() {
            let Command { name, .. } = &received.command;
            received.refusal = rules::refusal(repository, &received.command)?;
            let arguments = vec![
                name.as_bstr().to_owned(),
                received.command.old_id(hash).to_string().into(),
                received.command.new_id(hash).to_string().into(),
            ];
            if received.refusal.is_none() && !hooks.run("update", arguments, BString::default())? {
                received.refusal = Some("hook declined".to_owned());
            }
        }
        if request.is_atomic {
            if request.commands.iter().any(Received::is_refused) {
                request.refuse_all("atomic push failure");
            }
            update::apply(repository, &mut request.commands);
        } else {
            for received in &mut request.commands {
                update::apply(repository, slice::from_mut(received));
            }
        }
        let updated = request
            .accepted()
            .map(|received| received.command.name.as_bstr().to_owned())
            .collect::<Vec<_>>();
        if !updated.is_empty() {
            hooks.tell("post-receive", Vec::new(), request.lines(hash))?;
            hooks.tell("post-update", updated, BString::default())?;
        }
        Ok(())
    }
}

/// The file that protects new objects until a ref needs them.
struct KeepFile(PathBuf);

impl Drop for KeepFile {
    fn drop(&mut self) {
        // If the file stays, no better pack replaces this one, and the objects can
        // still be read.
        let _ = fs::remove_file(&self.0);
    }
}

/// Runs the hooks of the repository that is pushed to.
struct ReceiveHooks<'a, Output> {
    runner: Option<&'a dyn HookRunner>,
    repository: &'a Repository,
    output: &'a mut Output,
}

impl<Output: Write> ReceiveHooks<'_, Output> {
    /// Run a hook, pass on what it writes, and say whether it accepts the push.
    fn run(
        &mut self,
        name: &'static str,
        arguments: Vec<BString>,
        input: BString,
    ) -> RemoteResult<bool> {
        let call = HookCall {
            git_dir: self.repository.git_dir().to_owned(),
            directory: self.repository.git_dir().to_owned(),
            name,
            arguments,
            input,
        };
        let HookOutcome { accepted, output } = hook::run(self.runner, &call)?;
        self.pass_on(&output)?;
        Ok(accepted)
    }

    /// Run a hook after the refs were updated, which it cannot refuse any more. That
    /// it cannot be run is a message for the same reason.
    fn tell(
        &mut self,
        name: &'static str,
        arguments: Vec<BString>,
        input: BString,
    ) -> RemoteResult<()> {
        match self.run(name, arguments, input) {
            Err(error @ RemoteError::Hook { .. }) => {
                self.pass_on(format!("error: {error}\n").as_bytes())
            }
            outcome => outcome.map(drop),
        }
    }

    fn pass_on(&mut self, message: &[u8]) -> RemoteResult<()> {
        let mut band = BandWriter {
            output: &mut *self.output,
            band: Channel::Progress,
        };
        band.write_all(message).map_err(closed)
    }
}

impl Received {
    fn is_refused(&self) -> bool {
        self.refusal.is_some()
    }
}

impl Request {
    fn parse(lines: &[BString]) -> RemoteResult<Self> {
        let mut is_atomic = false;
        let mut commands = Vec::new();
        for line in lines {
            let (line, capabilities) = line.split_once_str(b"\0").unwrap_or((line, b""));
            is_atomic |= capabilities
                .split_str(" ")
                .any(|capability| capability == b"atomic");
            let command = parse_command(line.as_bstr()).ok_or_else(|| RemoteError::Protocol {
                reason: format!("“{}” is not a command", line.as_bstr()),
            })?;
            commands.push(Received {
                command,
                refusal: None,
            });
        }
        Ok(Self {
            commands,
            is_atomic,
        })
    }

    fn brings_objects(&self) -> bool {
        self.commands
            .iter()
            .any(|received| received.command.new.is_some())
    }

    fn accepted(&mut self) -> impl Iterator<Item = &mut Received> {
        self.commands
            .iter_mut()
            .filter(|received| !received.is_refused())
    }

    fn refuse_all(&mut self, reason: &str) {
        for received in self.accepted() {
            received.refusal = Some(reason.to_owned());
        }
    }

    /// The commands that are not refused, as the hooks read them.
    fn lines(&mut self, hash: Kind) -> BString {
        let mut lines = BString::default();
        for Received { command, .. } in self.accepted() {
            lines.extend_from_slice(
                format!("{} {} ", command.old_id(hash), command.new_id(hash)).as_bytes(),
            );
            lines.extend_from_slice(command.name.as_bstr());
            lines.push(b'\n');
        }
        lines
    }
}

fn parse_command(line: &BStr) -> Option<Command> {
    let (old, rest) = take_id(line)?;
    let (new, name) = take_id(rest)?;
    Some(Command {
        name: RefName::new(name).ok()?,
        old,
        new,
    })
}

/// An id, where all zeros stand for nothing, and what follows the space after it.
fn take_id(line: &[u8]) -> Option<(Option<ObjectId>, &[u8])> {
    let (id, rest) = line.split_once_str(b" ")?;
    let id = ObjectId::from_hex(id).ok()?;
    Some(((!id.is_null()).then_some(id), rest))
}

fn advertise(repository: &Repository, output: &mut impl Write) -> RemoteResult<()> {
    let hash = repository.object_hash();
    let mut capabilities = Some(format!("\0{CAPABILITIES} object-format={hash}"));
    let mut advertise = |id: ObjectId, name: &BStr| {
        let mut line = BString::from(format!("{id} "));
        line.extend_from_slice(name);
        line.extend_from_slice(capabilities.take().unwrap_or_default().as_bytes());
        write_line(output, line)
    };
    let mut is_empty = true;
    for reference in repository.references()?.all()? {
        let mut reference = reference?;
        let name = reference.name().as_bstr().to_owned();
        if let Ok(id) = reference.follow_to_object() {
            advertise(id.detach(), name.as_bstr())?;
            is_empty = false;
        }
    }
    if is_empty {
        advertise(hash.null(), b"capabilities^{}".as_bstr())?;
    }
    end_message(output)
}

/// Tell the client what became of its commands. The lines of the report are a
/// message within the message that is divided into bands.
fn report(unpacked: &str, request: &Request, output: &mut impl Write) -> RemoteResult<()> {
    let mut report = Vec::new();
    write_line(&mut report, unpacked)?;
    for Received { command, refusal } in &request.commands {
        let (verdict, reason) = match refusal {
            Some(reason) => ("ng ", format!(" {}", reason.replace('\n', " "))),
            None => ("ok ", String::new()),
        };
        let line = [
            verdict.as_bytes(),
            command.name.as_bstr(),
            reason.as_bytes(),
        ];
        write_line(&mut report, line.concat())?;
    }
    end_message(&mut report)?;
    let mut band = BandWriter {
        output: &mut *output,
        band: Channel::Data,
    };
    io::copy(&mut report.as_slice(), &mut band).map_err(closed)?;
    end_message(output)
}
