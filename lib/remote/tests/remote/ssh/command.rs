//! Connecting with the program that the user configured, which git runs in the
//! same way.

use crate::support::{follower, noise, open, origin, program, push, ref_name, session};
use command_extra::CommandExtra;
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    FetchOptions, PushOptions, PushReport, PushSource, PushSpec, RemoteError, RemoteResult,
    Session, fetch,
};
use pretty_assertions::assert_eq;
use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    path::Path,
    thread,
    time::{Duration, Instant},
};

/// Programs that stand in for `ssh`: they write down how they were called, and run
/// the command on this machine.
struct Scene {
    directory: Fixture,
}

/// What the user configured, where `@` is the directory of the programs.
#[derive(Clone, Copy, Debug)]
struct Case {
    config: &'static [(&'static str, &'static str)],
    variables: &'static [(&'static str, &'static str)],
    /// The part of the URL before the path.
    server: &'static str,
}

impl Scene {
    fn new() -> Self {
        let directory = Fixture::empty_directory();
        let source = Fixture::new();
        source.commit_file("file", "1", "one");
        let target = directory.join("it's!here.git");
        let target = target.to_str().expect("a temporary path");
        source.git(["clone", "--quiet", "--bare", ".", target]);
        let scene = Self { directory };
        for name in [
            "ssh",
            "a directory/ssh",
            "other",
            "plink",
            "putty",
            "TortoisePlink.exe",
        ] {
            scene.add(name, "case $1 in -G) exit 0;; esac");
        }
        scene.add("simple", "case $1 in -G) exit 1;; esac");
        scene
    }

    /// Add a program that runs `script` before the command.
    fn add(&self, name: &str, script: &str) {
        let log = self.directory.join("log");
        let body = format!(
            "#!/bin/sh\n\
             exec 3>> '{}'\n\
             printf '%s' '{name}' >&3\n\
             printf ' <%s>' \"$@\" >&3\n\
             echo \" $GIT_PROTOCOL$EXTRA\" \"$(ls -d .git)\" >&3\n\
             exec 3>&-\n\
             {script}\n\
             for last; do :; done\n\
             exec sh -c \"$last\"\n",
            log.display(),
        );
        self.directory.write(name, body);
        let executable = Permissions::from_mode(0o755);
        fs::set_permissions(self.directory.join(name), executable).expect("make it a program");
    }

    /// What the programs were called with since the last time that this was asked.
    fn calls(&self) -> String {
        let log = self.directory.join("log");
        let calls = fs::read_to_string(&log).unwrap_or_default();
        fs::write(log, "").expect("empty the log");
        calls
    }

    fn here(&self, text: &str) -> String {
        let directory = self.directory.path().to_str().expect("a temporary path");
        text.replace('@', directory)
    }

    /// A repository whose remote is behind the program of `case`.
    fn follower(&self, case: Case) -> Fixture {
        let path = self.directory.join("it's!here.git");
        let follower = follower(&format!("{}{}", case.server, path.display()));
        for (key, value) in case.config {
            follower.git(["config", key, &self.here(value)]);
        }
        follower.commit_file("other", "2", "two");
        follower
    }

    fn session(&self, case: Case) -> Session {
        let variables = case.variables.iter();
        let variables = variables.map(|(name, value)| ((*name).to_owned(), self.here(value)));
        let path = std::env::var("PATH").expect("tests run with a path");
        Session {
            environment: variables.chain([("PATH".to_owned(), path)]).collect(),
            ..session()
        }
    }

    /// What happens where this program fetches, and then pushes.
    fn calls_by_gitgrs(&self, case: Case) -> String {
        let follower = self.follower(case);
        let session = self.session(case);
        try_fetch(&follower, &session).expect("fetch");
        let report = self.try_push(&follower, case).expect("push");
        assert_eq!(report.rejected().count(), 0);
        self.calls()
    }

    fn try_push(&self, follower: &Fixture, case: Case) -> RemoteResult<PushReport> {
        let spec = PushSpec {
            source: Some(PushSource::Ref(ref_name("refs/heads/main"))),
            destination: ref_name("refs/heads/by-gitgrs"),
            force: false,
            expected: None,
        };
        let options = PushOptions::default();
        push(
            &open(follower),
            &origin(),
            &[spec],
            &options,
            &self.session(case),
        )
    }

    /// What happens where git fetches, and then pushes.
    fn calls_by_git(&self, case: Case) -> String {
        let follower = self.follower(case);
        for arguments in [
            ["fetch", "--quiet", "origin"],
            ["push", "--quiet", "origin:main:by-git"],
        ] {
            let arguments = arguments
                .iter()
                .flat_map(|argument| argument.splitn(2, ':'));
            let variables = case.variables.iter();
            let status = program("git")
                .with_current_dir(follower.path())
                .with_args(arguments)
                .with_envs(variables.map(|(name, value)| (name, self.here(value))))
                .status()
                .expect("run git");
            assert!(status.success(), "{case:?}");
        }
        self.calls()
    }
}

fn try_fetch(follower: &Fixture, session: &Session) -> RemoteResult<()> {
    let options = FetchOptions::default();
    fetch(&open(follower), &origin(), options, session).map(|_| ())
}

const NOTHING: Case = Case {
    config: &[],
    variables: &[],
    server: "",
};

const PORT: &str = "ssh://git@server:2222";
const NO_PORT: &str = "ssh://git@server";

const CASES: &[Case] = &[
    Case {
        config: &[("core.sshCommand", "@/ssh -i 'my key'")],
        variables: &[("GIT_SSH", "@/other"), ("EXTRA", " here")],
        server: PORT,
    },
    Case {
        config: &[("core.sshCommand", "@/other")],
        variables: &[("GIT_SSH_COMMAND", "'@/a directory/ssh' -v")],
        server: "git@server:",
    },
    Case {
        variables: &[("GIT_SSH", "@/a directory/ssh")],
        server: "ssh://[::1]:22",
        ..NOTHING
    },
    Case {
        variables: &[("GIT_SSH_COMMAND", "EXTRA=' extra' @/ssh")],
        server: "ssh://server",
        ..NOTHING
    },
    Case {
        variables: &[("GIT_SSH", "@/other")],
        server: PORT,
        ..NOTHING
    },
    Case {
        variables: &[("GIT_SSH", "@/simple")],
        server: NO_PORT,
        ..NOTHING
    },
    Case {
        variables: &[("GIT_SSH", "@/plink")],
        server: PORT,
        ..NOTHING
    },
    Case {
        variables: &[("GIT_SSH", "@/putty")],
        server: PORT,
        ..NOTHING
    },
    Case {
        variables: &[("GIT_SSH_COMMAND", "@/TortoisePlink.exe")],
        server: PORT,
        ..NOTHING
    },
    Case {
        config: &[("ssh.variant", "simple")],
        variables: &[("GIT_SSH", "@/ssh")],
        server: NO_PORT,
    },
    Case {
        config: &[("ssh.variant", "simple")],
        variables: &[("GIT_SSH", "@/ssh"), ("GIT_SSH_VARIANT", "putty")],
        server: PORT,
    },
    Case {
        config: &[("ssh.variant", "simple")],
        variables: &[("GIT_SSH", "@/plink"), ("GIT_SSH_VARIANT", "auto")],
        server: PORT,
    },
    Case {
        config: &[("ssh.variant", "something")],
        variables: &[("GIT_SSH", "@/simple")],
        server: PORT,
    },
];

#[test]
fn a_configured_program_is_run_as_git_runs_it() {
    let scene = Scene::new();
    for case in CASES {
        let calls = scene.calls_by_gitgrs(*case);
        assert_eq!(calls, scene.calls_by_git(*case), "{case:?}");
    }
}

/// A program of which the test says what it does.
const OWN_SCRIPT: Case = Case {
    config: &[],
    variables: &[("GIT_SSH_COMMAND", "@/own-script -v")],
    server: "ssh://server",
};

/// The program of [`OWN_SCRIPT`], started without a shell.
const OWN_PROGRAM: Case = Case {
    variables: &[("GIT_SSH", "@/own-script")],
    ..OWN_SCRIPT
};

impl Scene {
    fn with_script(script: &str) -> Self {
        let scene = Self::new();
        scene.add(
            "own-script",
            &format!("case $1 in -G) exit;; esac\n{script}"),
        );
        scene
    }

    /// Why nothing could be fetched, where `@` is the directory of the programs.
    fn error(&self, case: Case) -> String {
        let error = try_fetch(&self.follower(case), &self.session(case)).expect_err("it fails");
        let directory = self.directory.path().to_str().expect("a temporary path");
        error.to_string().replace(directory, "@")
    }
}

#[test]
fn what_a_program_complains_about_is_shown() {
    for (script, reason) in [
        (
            "echo 'Permission denied (publickey).' >&2; exit 255",
            "SSH: “@/own-script -v” has failed: Permission denied (publickey).",
        ),
        (
            "exit 1",
            "SSH: “@/own-script -v” has failed without a message",
        ),
        // What goes on in the background holds the standard error open. It ends after twenty
        // seconds, or as soon as its directory is gone.
        (
            r#"for i in $(seq 200); do [ -e "$0" ] || exit; sleep 0.1; done < /dev/null > /dev/null &
             echo sorry >&2; exit 1"#,
            "SSH: “@/own-script -v” has failed: sorry",
        ),
        (
            r#"echo "fatal: '/x' does not appear to be a git repository" >&2; exit 128"#,
            "there is no repository at ssh://server@/it's!here.git",
        ),
    ] {
        let start = Instant::now();
        assert_eq!(Scene::with_script(script).error(OWN_SCRIPT), reason);
        assert!(start.elapsed() < Duration::from_secs(15));
    }
}

/// The program waits for the end of its input after the end of its output.
#[test]
fn a_program_that_says_nothing_learns_that_the_connection_ends() {
    let scene = Scene::with_script("exec >&-; cat > /dev/null; echo late >&2; exit 1");
    assert_eq!(
        scene.error(OWN_PROGRAM),
        "SSH: “@/own-script” has failed: late",
    );
}

#[test]
fn what_a_program_says_without_failing_does_not_matter() {
    let scene = Scene::with_script("head -c 300000 /dev/zero >&2");
    try_fetch(&scene.follower(OWN_SCRIPT), &scene.session(OWN_SCRIPT)).expect("fetch");
}

/// Cargo sets the variable for this test.
#[test]
fn a_program_sees_the_variables_of_the_session_alone() {
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    let scene = Scene::with_script(r#"test -z "$CARGO_MANIFEST_DIR" || exit 1"#);
    try_fetch(&scene.follower(OWN_SCRIPT), &scene.session(OWN_SCRIPT)).expect("fetch");
}

#[test]
fn a_program_that_cannot_be_called_is_an_error() {
    let scene = Scene::new();
    let error = |variables, server| {
        scene.error(Case {
            variables,
            server,
            ..NOTHING
        })
    };
    assert_eq!(
        error(&[("GIT_SSH", "@/absent")], "ssh://server"),
        "SSH: cannot start “@/absent”: No such file or directory (os error 2)",
    );
    let absent = error(&[("GIT_SSH_COMMAND", "@/absent")], "ssh://server");
    assert!(absent.contains("not found"), "{absent}");
    let simple = error(&[("GIT_SSH", "@/simple")], "ssh://server:22");
    assert!(
        simple.contains("“@/simple” cannot be told the port 22."),
        "{simple}",
    );
    scene.calls();
    let dash = error(&[("GIT_SSH", "@/ssh")], "ssh://-oProxyCommand=x");
    assert!(dash.contains("starts with a dash"), "{dash}");
    assert_eq!(scene.calls(), "");
}

/// Whether a program has written its id to a file.
fn has_started(file: &Path) -> bool {
    fs::read_to_string(file).is_ok_and(|id| id.ends_with('\n'))
}

#[test]
fn a_silent_program_ends_with_a_cancellation() {
    let scene = Scene::with_script(r#"echo $$ > "$0.pid"; exec sleep 600"#);
    let session = scene.session(OWN_PROGRAM);
    let pid = scene.directory.join("own-script.pid");
    let follower = scene.follower(OWN_PROGRAM);
    let error = thread::scope(|scope| {
        scope.spawn(|| {
            while !has_started(&pid) {
                thread::sleep(Duration::from_millis(5));
            }
            session.cancel.cancel();
        });
        try_fetch(&follower, &session).expect_err("cancelled")
    });
    assert!(matches!(error, RemoteError::Cancelled), "{error:?}");
    let pid = fs::read_to_string(pid).expect("the program has started");
    assert!(!Path::new("/proc").join(pid.trim()).exists());
}

/// The program stops reading in the middle of a push.
#[test]
fn a_program_that_ends_early_says_why_to_a_push() {
    let scene = Scene::with_script(
        "for last; do :; done\n\
         sh -c \"$last\" < /dev/null 2> /dev/null\n\
         head -c 1000 > /dev/null; echo sorry >&2; exit 1",
    );
    let follower = scene.follower(OWN_SCRIPT);
    follower.commit_file("noise", noise(3_000_000), "noise");
    let error = scene.try_push(&follower, OWN_SCRIPT).expect_err("it fails");
    assert!(error.to_string().ends_with("has failed: sorry"), "{error}");
}
