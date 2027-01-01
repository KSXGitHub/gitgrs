use super::{Credential, Secret};
use crate::{Environment, RemoteResult, RemoteUrl, interruptible::interruptible};
use bstr::{BStr, BString, ByteSlice};
use gitgrs_worker::Cancel;
use gix::credentials::{
    Program,
    helper::{Action, Cascade, NextAction, invoke},
    program::Kind,
    protocol::Context,
};
use std::{
    env,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

/// Where git keeps the helpers that come with it.
const GIT_PROGRAM_DIRECTORIES: [&str; 5] = [
    "/usr/lib/git-core",
    "/usr/libexec/git-core",
    "/usr/local/libexec/git-core",
    "/usr/local/lib/git-core",
    "/opt/homebrew/libexec/git-core",
];

/// The credential helpers that the user configured for one URL.
pub(super) struct Helpers {
    programs: Vec<Kind>,
    request: Context,
}

/// What the helpers answered together.
pub(super) enum HelperAnswer {
    Credential {
        credential: Credential,
        receipt: NextAction,
    },
    Nothing,
    /// One of them wants nobody else to be asked, the user included.
    Quit,
}

impl Helpers {
    pub(super) fn configured(
        repository: &gix::Repository,
        environment: &Environment,
        url: &RemoteUrl,
    ) -> RemoteResult<Self> {
        let config = repository.config_snapshot();
        let (cascade, action, _) = config.credential_helpers(url.inner().clone())?;
        let mut request = Context::default();
        if let Action::Get(context) = action {
            request = context;
        }
        request.destructure_url_in_place(cascade.use_http_path)?;
        request.url = None;
        request.password = None;
        Ok(Self {
            programs: runnable_programs(cascade, environment),
            request,
        })
    }

    /// Whether there are any.
    pub(super) fn are_configured(&self) -> bool {
        !self.programs.is_empty()
    }

    /// The user name that the URL or the configuration gives.
    pub(super) fn user(&self) -> Option<&str> {
        self.request.username.as_deref()
    }

    /// The first complete answer. A helper that fails counts as one that has no
    /// answer, as it does for git.
    pub(super) fn ask(&self, cancel: &Cancel) -> RemoteResult<HelperAnswer> {
        let mut request = self.request.clone();
        for program in &self.programs {
            let action = Action::Get(request.clone());
            let Some(outcome) = run(cancel, program, action)? else {
                continue;
            };
            let mut answer = self.complete(&outcome.next);
            request.username = outcome.username.or(request.username);
            request.password = outcome.password.or(request.password);
            if let (Some(user), Some(password)) = (&request.username, &request.password) {
                answer.username = Some(user.clone());
                answer.password = Some(password.clone());
                return Ok(HelperAnswer::Credential {
                    credential: Credential {
                        user: user.clone(),
                        password: Secret::new(password.clone()),
                    },
                    receipt: answer.into(),
                });
            }
            if outcome.quit {
                return Ok(HelperAnswer::Quit);
            }
        }
        Ok(HelperAnswer::Nothing)
    }

    /// Everything that a helper answered, along with what it was asked. The
    /// helpers want both back, such as the time when a password expires and the
    /// host that it is for.
    fn complete(&self, answer: &NextAction) -> Context {
        let said = match answer.clone().store() {
            Action::Store(said) | Action::Erase(said) => said,
            Action::Get(_) => BString::default(),
        };
        let said = Context::from_bytes(&said, self.request.options).unwrap_or_default();
        let asked = self.request.clone();
        Context {
            protocol: asked.protocol,
            host: asked.host,
            path: asked.path,
            ..said
        }
    }

    /// What to tell the helpers about a credential that none of them gave.
    pub(super) fn receipt(&self, credential: &Credential) -> NextAction {
        NextAction::from(Context {
            username: Some(credential.user.clone()),
            password: Some(credential.password.expose().to_owned()),
            ..self.request.clone()
        })
    }

    pub(super) fn store(&self, cancel: &Cancel, receipt: NextAction) -> RemoteResult<()> {
        self.tell_all(cancel, &receipt.store())
    }

    pub(super) fn erase(&self, cancel: &Cancel, receipt: NextAction) -> RemoteResult<()> {
        self.tell_all(cancel, &receipt.erase())
    }

    fn tell_all(&self, cancel: &Cancel, action: &Action) -> RemoteResult<()> {
        for program in &self.programs {
            run(cancel, program, action.clone())?;
        }
        Ok(())
    }
}

fn run(
    cancel: &Cancel,
    program: &Kind,
    action: Action,
) -> RemoteResult<Option<gix::credentials::helper::Outcome>> {
    let mut program = Program::from_kind(program.clone()).suppress_stderr();
    let outcome = interruptible(cancel, move || invoke(&mut program, &action))?;
    Ok(outcome.unwrap_or_default())
}

fn runnable_programs(cascade: Cascade, environment: &Environment) -> Vec<Kind> {
    cascade
        .programs
        .into_iter()
        .filter_map(|program| match program.kind {
            Kind::Builtin => None,
            Kind::ExternalName { name_and_args } => {
                named_helper(name_and_args.as_bstr(), environment)
            }
            own @ (Kind::ExternalPath { .. } | Kind::ExternalShellScript(_)) => Some(own),
        })
        .collect()
}

/// The program that a helper such as `store --file=passwords` names. git starts
/// it through `git credential-store`, which would need git.
fn named_helper(name_and_arguments: &BStr, environment: &Environment) -> Option<Kind> {
    let (name, arguments) = name_and_arguments
        .split_once_str(" ")
        .map(|(name, arguments)| (name.as_bstr(), arguments.as_bstr()))
        .unwrap_or((name_and_arguments, BStr::new("")));
    let file_name = format!("git-credential-{}", name.to_str().ok()?);
    let program = program_directories(environment)
        .map(|directory| directory.join(&file_name))
        .find(|candidate| is_executable(candidate))?;
    let mut path_and_args = gix::quote::single(program.to_str()?.as_bytes().as_bstr());
    path_and_args.push(b' ');
    path_and_args.extend_from_slice(arguments);
    Some(Kind::ExternalPath {
        path_and_args: BString::from(path_and_args.trim_end()),
    })
}

fn program_directories(environment: &Environment) -> impl Iterator<Item = PathBuf> {
    let search_path = environment.get("PATH").unwrap_or_default().to_owned();
    let git_directory = environment.get("GIT_EXEC_PATH").map(PathBuf::from);
    git_directory
        .into_iter()
        .chain(env::split_paths(&search_path).collect::<Vec<_>>())
        .chain(GIT_PROGRAM_DIRECTORIES.into_iter().map(PathBuf::from))
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}
