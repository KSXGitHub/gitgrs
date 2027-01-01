//! The program that the user configured to connect with, in the place of the SSH
//! client of this crate. It is called in the way that git calls it.

use super::process::{Process, Running, cannot_start};
use crate::{Environment, RemoteError, RemoteResult, RemoteUrl, Session, config};
use command_extra::CommandExtra;
use gix::{Repository, bstr::ByteSlice};
use std::{
    ffi::{OsStr, OsString},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// A program, and what it is to connect to.
pub(super) struct SshCommand<'a> {
    program: Program,
    /// How the user says that the program is to be called.
    variant: Option<Variant>,
    /// Where the program runs.
    directory: PathBuf,
    url: &'a RemoteUrl,
    asks_for_version_two: bool,
    session: &'a Session,
}

#[derive(Debug, Eq, PartialEq)]
enum Program {
    /// A command line for a shell.
    Line(OsString),
    Path(OsString),
}

/// What a program understands, as `ssh.variant` names it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Variant {
    Ssh,
    Plink,
    TortoisePlink,
    Simple,
}

impl<'a> SshCommand<'a> {
    /// Nothing unless the user configured a program.
    pub(super) fn configured(
        repository: &Repository,
        url: &'a RemoteUrl,
        asks_for_version_two: bool,
        session: &'a Session,
    ) -> Option<Self> {
        Some(Self {
            program: Program::configured(repository, &session.environment)?,
            variant: Variant::configured(repository, &session.environment),
            directory: repository
                .workdir()
                .unwrap_or_else(|| repository.git_dir())
                .to_owned(),
            url,
            asks_for_version_two,
            session,
        })
    }

    /// Start the program, which runs `command` on the server.
    pub(super) fn start(&self, command: &[u8]) -> RemoteResult<Process> {
        let variant = match self.variant.or_else(|| self.program.variant()) {
            Some(variant) => variant,
            None => self.find_variant()?,
        };
        let program = self
            .prepare(None, variant)?
            .with_arg(OsStr::from_bytes(command));
        Process::start(program, self.program.name(), self.url, &self.session.cancel)
    }

    /// Ask an unknown program to print its configuration, which one that
    /// understands the options of OpenSSH does.
    fn find_variant(&self) -> RemoteResult<Variant> {
        let program = self
            .prepare(Some("-G"), Variant::Ssh)?
            .with_stdin(Stdio::null())
            .with_stdout(Stdio::null())
            .with_stderr(Stdio::null());
        let running = Running::start(program, &self.session.cancel);
        let status = running
            .map_err(|error| cannot_start(&self.program.name(), &error))?
            .wait()?;
        Ok(if status.success() {
            Variant::Ssh
        } else {
            Variant::Simple
        })
    }

    /// The program with everything that goes before the command.
    fn prepare(&self, first_option: Option<&str>, variant: Variant) -> RemoteResult<Command> {
        let mut program = self
            .program
            .prepare()
            .with_no_env()
            .with_envs(self.session.environment.iter())
            .with_current_dir(&self.directory)
            .with_args(first_option);
        if variant == Variant::Ssh && self.asks_for_version_two {
            program = program
                .with_args(["-o", "SendEnv=GIT_PROTOCOL"])
                .with_env("GIT_PROTOCOL", "version=2");
        }
        if variant == Variant::TortoisePlink {
            program = program.with_arg("-batch");
        }
        if let Some(port) = self.url.inner().port {
            let option = match variant {
                Variant::Ssh => "-p",
                Variant::Plink | Variant::TortoisePlink => "-P",
                Variant::Simple => return Err(self.takes_no_port(port)),
            };
            program = program.with_args([option, &port.to_string()]);
        }
        Ok(program.with_arg(self.server()?))
    }

    fn takes_no_port(&self, port: u16) -> RemoteError {
        RemoteError::Ssh {
            reason: format!(
                "“{}” cannot be told the port {port}. If it understands the options of OpenSSH, \
                 set ssh.variant to ssh in your git configuration",
                self.program.name(),
            ),
        }
    }

    /// The server as the program reads it, which has its own configuration.
    fn server(&self) -> RemoteResult<String> {
        let host = self.url.host();
        let server = match self.url.inner().user() {
            Some(user) => format!("{user}@{host}"),
            None => host.to_owned(),
        };
        if server.starts_with('-') {
            return Err(RemoteError::InvalidUrl {
                url: self.url.to_string(),
                reason: "the server starts with a dash".to_owned(),
            });
        }
        Ok(server)
    }
}

impl Program {
    /// What the user configured. A repository of another user has no say.
    fn configured(repository: &Repository, environment: &Environment) -> Option<Self> {
        let line = environment.get("GIT_SSH_COMMAND").map(OsStr::to_owned);
        let line = line.or_else(|| {
            let line = config::trusted(repository, "core.sshCommand")?;
            Some(line.to_os_str_lossy().into_owned())
        });
        let path = || environment.get("GIT_SSH").map(OsStr::to_owned);
        line.map(Self::Line).or_else(|| path().map(Self::Path))
    }

    fn prepare(&self) -> Command {
        match self {
            Self::Path(path) => Command::new(path),
            Self::Line(line) => {
                let mut script = line.clone();
                script.push(r#" "$@""#);
                Command::new("/bin/sh")
                    .with_arg("-c")
                    .with_arg(script)
                    .with_arg(line)
            }
        }
    }

    fn name(&self) -> String {
        let (Self::Line(name) | Self::Path(name)) = self;
        name.to_string_lossy().into_owned()
    }

    /// What the name of the file says about the program.
    fn variant(&self) -> Option<Variant> {
        let path = match self {
            Self::Line(_) => first_word(&self.name()),
            Self::Path(_) => self.name(),
        };
        let name = Path::new(&path).file_name()?.to_str()?.to_ascii_lowercase();
        match name.strip_suffix(".exe").unwrap_or(&name) {
            "ssh" => Some(Variant::Ssh),
            "plink" => Some(Variant::Plink),
            "tortoiseplink" => Some(Variant::TortoisePlink),
            _ => None,
        }
    }
}

impl Variant {
    /// What the user says, or nothing to have it found out.
    fn configured(repository: &Repository, environment: &Environment) -> Option<Self> {
        let name = environment.text("GIT_SSH_VARIANT").map(str::to_owned);
        let name = name.or_else(|| {
            let name = config::trusted(repository, "ssh.variant")?;
            Some(name.to_string())
        })?;
        match name.as_str() {
            "auto" => None,
            "plink" | "putty" => Some(Self::Plink),
            "tortoiseplink" => Some(Self::TortoisePlink),
            "simple" => Some(Self::Simple),
            _ => Some(Self::Ssh),
        }
    }
}

/// The first word of a command line, without the quotes that a shell takes away.
fn first_word(line: &str) -> String {
    let mut word = String::new();
    let mut quote = None;
    let mut rest = line.trim_start().chars();
    while let Some(character) = rest.next() {
        match (quote, character) {
            (Some(opened), _) if opened == character => quote = None,
            (None, '\'' | '"') => quote = Some(character),
            (None | Some('"'), '\\') => word.extend(rest.next()),
            (None, _) if character.is_whitespace() => break,
            _ => word.push(character),
        }
    }
    word
}

#[cfg(test)]
mod tests;
