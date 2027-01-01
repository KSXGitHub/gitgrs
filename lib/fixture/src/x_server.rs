use command_extra::CommandExtra;
use std::{
    io::{BufRead, BufReader, Write, stderr},
    process::{Child, Command, Stdio},
};

/// An X server without a screen, which ends with the test.
pub struct XServer {
    process: Child,
    display: String,
}

impl XServer {
    /// Start one. `None` on a machine without Xvfb, where the test is skipped.
    #[must_use]
    pub fn start() -> Option<Self> {
        Self::start_with(&[])
    }

    /// Start one that cannot share memory with a program, as if it ran on another computer.
    #[must_use]
    pub fn start_without_shared_memory() -> Option<Self> {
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
                .expect("write to stderr");
                None
            }
        }
    }

    fn new(mut process: Child) -> Self {
        let mut number = String::new();
        let output = process.stdout.take().expect("the output is a pipe");
        BufReader::new(output)
            .read_line(&mut number)
            .expect("read the number of the display");
        Self {
            process,
            display: format!(":{}", number.trim()),
        }
    }

    /// What `DISPLAY` is to say.
    #[must_use]
    pub fn display(&self) -> &str {
        &self.display
    }

    /// Stop it while programs are connected.
    pub fn kill(&mut self) {
        self.process.kill().expect("stop Xvfb");
        self.process.wait().expect("wait for Xvfb");
    }
}

impl Drop for XServer {
    fn drop(&mut self) {
        self.kill();
    }
}
