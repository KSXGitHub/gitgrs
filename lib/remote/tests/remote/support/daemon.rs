use super::program;
use command_extra::CommandExtra;
use std::{
    net::{TcpListener, TcpStream},
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    process::Stdio,
    thread,
};

/// Serves the repositories below a directory with `git daemon`.
pub struct Daemon {
    port: u16,
}

impl Daemon {
    pub fn start(directory: &Path) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind to a free port");
        let port = listener.local_addr().expect("the port").port();
        let directory = directory.to_owned();
        // The thread waits for connections until the tests are over.
        thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                let directory = directory.clone();
                thread::spawn(move || serve(connection, directory));
            }
        });
        Self { port }
    }

    pub fn url(&self, repository: &str) -> String {
        format!("git://127.0.0.1:{}/{repository}", self.port)
    }
}

fn serve(connection: TcpStream, directory: PathBuf) {
    let output = connection.try_clone().expect("share the connection");
    program("git")
        .with_args(["daemon", "--inetd", "--export-all"])
        .with_arg("--enable=receive-pack")
        .with_arg(format!("--base-path={}", directory.display()))
        .with_stdin(Stdio::from(OwnedFd::from(connection)))
        .with_stdout(Stdio::from(OwnedFd::from(output)))
        .with_stderr(Stdio::null())
        .status()
        .expect("run git daemon");
}
