//! What is asked about the address of somebody, and where.

use super::Person;
use bstr::ByteSlice;
use derive_more::{Display, Error, From};
use gitgrs_forge::{Account, Answer, AskError, Forges, Place, Question};
use gitgrs_git::{
    CommitId, Contribution, ContributionSearch, GitError, RefSnapshot, RemoteName, Repository, Role,
};
use gitgrs_remote::{Environment, hosted_repository};
use gitgrs_worker::Cancel;
use std::{
    collections::HashMap,
    slice,
    sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError},
};

/// How many commits are looked at for one that the remote has.
const MOST_COMMITS: usize = 50_000;

/// Who is asked about.
#[derive(Debug)]
pub(crate) struct Subject {
    pub(crate) repository: Repository,
    pub(crate) snapshot: Arc<RefSnapshot>,
    pub(crate) person: Person,
}

/// Asks the servers about one address.
#[derive(Debug)]
pub(super) struct Search {
    pub(super) subject: Subject,
    forges: Forges,
    /// The newest commit that was fetched from each remote and that the address is in. They are
    /// looked for only if a server needs one.
    fetched: OnceLock<Result<Vec<Option<Contribution>>, String>>,
}

/// How it is known whose an address is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Proof {
    /// The server was asked about this commit.
    Commit(CommitId),
    /// The server has made up the address for the account.
    Address,
    /// The server has a commit of the same author in any repository.
    PublicCommit,
}

/// What is known about the accounts at a server.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Finding {
    Account {
        account: Account,
        proof: Proof,
    },
    /// The address belongs to no account, according to this commit.
    Nobody(CommitId),
    /// The server does not have this commit.
    UnknownCommit(CommitId),
    /// The server shows no such repository.
    NoRepository,
    /// There is no commit to ask about.
    NoCommit {
        /// Whether the server has looked for one in every repository.
        is_searched: bool,
    },
}

impl Finding {
    fn of(answer: Answer, about: CommitId) -> Self {
        match answer {
            Answer::Account(account) => Self::Account {
                account,
                proof: Proof::Commit(about),
            },
            Answer::Nobody => Self::Nobody(about),
            Answer::NoCommit | Answer::AuthorsOnly => Self::UnknownCommit(about),
            Answer::NoRepository => Self::NoRepository,
        }
    }
}

/// Where the repository of some remotes is.
#[derive(Clone, Debug)]
pub(super) enum Server {
    Website(Place),
    /// There is nobody to ask about it.
    None(String),
}

impl Server {
    /// Whether one question is enough for both.
    fn is_same(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Website(one), Self::Website(other)) if one == other)
    }
}

#[derive(Debug, Display, Error, From)]
pub(super) enum SearchError {
    Ask(AskError),
    #[display("The history could not be read: {_0}")]
    Git(GitError),
    #[display("The history could not be read: {_0}")]
    #[error(ignore)]
    #[from(ignore)]
    History(String),
}

/// A repository on a server, and an address in small letters.
type Asked = (Place, Vec<u8>);

/// What the servers have said since the program was started.
static KNOWN: LazyLock<Mutex<HashMap<Asked, Finding>>> = LazyLock::new(Mutex::default);

/// What GitHub has found for an address since then. It lets somebody search only a few times in
/// a minute.
static SEARCHED: LazyLock<Mutex<HashMap<Vec<u8>, Answer>>> = LazyLock::new(Mutex::default);

/// The servers of the remotes, each of them with the remotes that have the same repository.
pub(super) fn servers(repository: &Repository, remotes: &[RemoteName]) -> Vec<Group> {
    let environment = Environment::current();
    let mut groups = Vec::<Group>::new();
    for remote in remotes {
        let server = server(repository, remote, &environment);
        let known = groups
            .iter_mut()
            .find(|group| group.server.is_same(&server));
        match known {
            Some(group) => group.remotes.push(remote.clone()),
            None => groups.push(Group {
                server,
                remotes: vec![remote.clone()],
            }),
        }
    }
    groups
}

/// The remotes that one question is for.
#[derive(Clone, Debug)]
pub(super) struct Group {
    pub(super) server: Server,
    pub(super) remotes: Vec<RemoteName>,
}

fn server(repository: &Repository, remote: &RemoteName, environment: &Environment) -> Server {
    let hosted = match hosted_repository(repository, remote, environment) {
        Ok(Some(hosted)) => hosted,
        Ok(None) => {
            let reason = "It is on this computer, which has no accounts.";
            return Server::None(reason.to_owned());
        }
        Err(error) => return Server::None(error.to_string()),
    };
    let place = Place::new(hosted.is_encrypted, &hosted.host, hosted.port, &hosted.path);
    match place {
        Some(place) => Server::Website(place),
        None => Server::None("Its URL names no repository on a website.".to_owned()),
    }
}

impl Search {
    pub(super) fn new(subject: Subject, forges: Forges) -> Self {
        Self {
            subject,
            forges,
            fetched: OnceLock::new(),
        }
    }

    /// Find out whose the address is at a server. The server is asked about commits first,
    /// because it knows the new name of an account that was renamed.
    pub(super) fn ask(
        &self,
        place: &Place,
        remotes: &[RemoteName],
        cancel: &Cancel,
    ) -> Result<Finding, SearchError> {
        let asked = self.ask_about_commits(place, remotes, cancel);
        if matches!(asked, Ok(Finding::Account { .. })) {
            return asked;
        }
        let email = self.subject.person.email.to_str().unwrap_or_default();
        if let Some(account) = Account::named_by(email, place) {
            let proof = Proof::Address;
            return Ok(Finding::Account { account, proof });
        }
        if !leaves_hope(&asked) {
            return asked;
        }
        match (self.search(place, remotes, email, cancel)?, asked) {
            (Some(Answer::Account(account)), _) => {
                let proof = Proof::PublicCommit;
                Ok(Finding::Account { account, proof })
            }
            (Some(_), Ok(Finding::NoCommit { .. })) => Ok(Finding::NoCommit { is_searched: true }),
            (_, asked) => asked,
        }
    }

    /// Let GitHub look for a public commit of the address. That sends the address, so that it is
    /// done only if GitHub has it already, in the commit that the user has clicked.
    fn search(
        &self,
        place: &Place,
        remotes: &[RemoteName],
        email: &str,
        cancel: &Cancel,
    ) -> Result<Option<Answer>, SearchError> {
        if !Forges::can_search(place) {
            return Ok(None);
        }
        let key = email.to_ascii_lowercase().into_bytes();
        let known = SEARCHED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(answer) = known.get(&key) {
            return Ok(Some(answer.clone()));
        }
        drop(known);
        let Subject {
            repository, person, ..
        } = &self.subject;
        if !repository.reaches(&self.tips(remotes), person.commit, MOST_COMMITS, cancel)? {
            return Ok(None);
        }
        let is_cancelled = || cancel.is_cancelled();
        let answer = self.forges.search(place, email, is_cancelled)?;
        if let Some(answer) = &answer {
            let mut known = SEARCHED.lock().unwrap_or_else(PoisonError::into_inner);
            known.insert(key, answer.clone());
        }
        Ok(answer)
    }

    /// Ask a server about commits, unless it has said before whose the address is.
    fn ask_about_commits(
        &self,
        place: &Place,
        remotes: &[RemoteName],
        cancel: &Cancel,
    ) -> Result<Finding, SearchError> {
        let key = (
            place.clone(),
            self.subject.person.email.to_ascii_lowercase(),
        );
        let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(finding) = known.get(&key) {
            return Ok(finding.clone());
        }
        drop(known);
        let finding = self.ask_anew(place, remotes, cancel)?;
        if matches!(finding, Finding::Account { .. } | Finding::Nobody(_)) {
            let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
            known.insert(key, finding.clone());
        }
        Ok(finding)
    }

    /// Ask about the commit, and if that says nothing, about the newest one of the same address
    /// that was fetched from the remotes.
    fn ask_anew(
        &self,
        place: &Place,
        remotes: &[RemoteName],
        cancel: &Cancel,
    ) -> Result<Finding, SearchError> {
        let no_commit = Finding::NoCommit { is_searched: false };
        if let Some(contribution) = self.subject.person.contribution() {
            let answer = self.ask_about(place, contribution, cancel)?;
            if !matches!(answer, Answer::NoCommit | Answer::AuthorsOnly) {
                return Ok(Finding::of(answer, contribution.commit));
            }
        }
        let Some(fetched) = self.fetched_from(remotes, cancel)? else {
            return Ok(no_commit);
        };
        let answer = self.ask_about(place, fetched, cancel)?;
        if answer != Answer::AuthorsOnly {
            return Ok(Finding::of(answer, fetched.commit));
        }
        let authored = self.newest(&[Role::Author], &[self.tips(remotes)], cancel)?;
        match authored.into_iter().flatten().next() {
            Some(authored) => {
                let answer = self.ask_about(place, authored, cancel)?;
                Ok(Finding::of(answer, authored.commit))
            }
            None => Ok(no_commit),
        }
    }

    fn ask_about(
        &self,
        place: &Place,
        about: Contribution,
        cancel: &Cancel,
    ) -> Result<Answer, AskError> {
        let question = Question {
            place,
            commit: &about.commit.to_string(),
            role: match about.role {
                Role::Author => gitgrs_forge::Role::Author,
                Role::Committer => gitgrs_forge::Role::Committer,
            },
        };
        self.forges.ask(question, || cancel.is_cancelled())
    }

    /// The commit to ask about among those that were fetched from some remotes. The first server
    /// that needs one has all remotes looked through, and the others wait for that.
    fn fetched_from(
        &self,
        remotes: &[RemoteName],
        cancel: &Cancel,
    ) -> Result<Option<Contribution>, SearchError> {
        let all = &self.subject.snapshot.remotes;
        let found = self.fetched.get_or_init(|| {
            let tips: Vec<_> = all
                .iter()
                .map(|remote| self.tips(slice::from_ref(remote)))
                .collect();
            let found = self.newest(&[Role::Author, Role::Committer], &tips, cancel);
            found.map_err(|error| error.to_string())
        });
        let found = found.as_ref().map_err(Clone::clone);
        let found = found.map_err(SearchError::History)?;
        let mut found = all.iter().zip(found);
        Ok(found.find_map(|(remote, found)| found.filter(|_| remotes.contains(remote))))
    }

    fn newest(
        &self,
        roles: &[Role],
        histories: &[Vec<CommitId>],
        cancel: &Cancel,
    ) -> Result<Vec<Option<Contribution>>, GitError> {
        let search = ContributionSearch {
            email: self.subject.person.email.as_ref(),
            roles,
            except: self.subject.person.contribution().map(|known| known.commit),
            limit: MOST_COMMITS,
        };
        let repository = &self.subject.repository;
        repository.newest_contributions(&search, histories, cancel)
    }

    /// What was fetched from some remotes last.
    fn tips(&self, remotes: &[RemoteName]) -> Vec<CommitId> {
        let snapshot = &self.subject.snapshot;
        let refs = snapshot.refs.iter().filter(|reference| {
            let split = snapshot.split_remote(&reference.name);
            split.is_some_and(|(remote, _)| remotes.contains(remote))
        });
        refs.map(|reference| reference.commit).collect()
    }
}

/// Whether a search can still find what the questions about commits have not. It cannot if nobody
/// answers. A server without a commit that seems to come from it may be another one than the
/// commits were fetched from, and may not know the address either.
fn leaves_hope(asked: &Result<Finding, SearchError>) -> bool {
    match asked {
        Ok(finding) => !matches!(finding, Finding::UnknownCommit(_)),
        Err(SearchError::Ask(error)) => {
            matches!(error, AskError::Limited { .. } | AskError::SignInRequired)
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests;
