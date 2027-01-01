use command_extra::CommandExtra;
use std::{
    io::{BufRead, BufReader, Write, stderr},
    process::{Child, Command, Stdio},
};

/// An X server without a screen, which ends with the test.
pub(super) struct Server {
    process: Child,
    display: String,
}

impl Server {
    /// `None` on a machine without Xvfb, where the test is skipped.
    pub(super) fn start() -> Option<Self> {
        Self::start_with(&[])
    }

    pub(super) fn start_without_shared_memory() -> Option<Self> {
        Self::start_with(&["-extension", "MIT-SHM"])
    }

    fn start_with(arguments: &[&str]) -> Option<Self> {
        let process = Command::new("Xvfb")
            .with_args(["-displayfd", "1", "-noreset", "-nolisten", "tcp"])
            .with_args(["-screen", "0", "1000x800x24"])
            .with_args(arguments)
            .with_stdout(Stdio::piped())
            .with_stderr(Stdio::null())
            .spawn();
        match process {
            Ok(process) => Some(Self::new(process)),
            Err(error) => {
                writeln!(
                    stderr().lock(),
                    "skipped, because Xvfb does not run: {error}",
                )
                .unwrap();
                None
            }
        }
    }

    fn new(mut process: Child) -> Self {
        let mut number = String::new();
        let output = process.stdout.take().unwrap();
        BufReader::new(output).read_line(&mut number).unwrap();
        Self {
            process,
            display: format!(":{}", number.trim()),
        }
    }

    pub(super) fn display(&self) -> &str {
        &self.display
    }

    pub(super) fn kill(&mut self) {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.kill();
    }
}
