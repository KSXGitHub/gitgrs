use crate::{
    RemoteResult, RemoteUrl, Session,
    config::{self, Setting},
    fetch::{Received, Transfer, Transferred, find_remote},
    transport::{ChosenBy, check_allowed},
};
use gitgrs_git::{InvalidName, RemoteName};
use gix::{
    ObjectId, Remote, Repository,
    bstr::{BString, ByteSlice},
    error::Message,
    hash::Kind,
    refspec::{self, RefSpec, parse::Operation},
    remote::{
        Direction,
        fetch::{RefMap, Tags},
    },
};

/// What to fill a new repository from.
pub(super) struct Source<'a> {
    pub url: &'a RemoteUrl,
    pub chosen_by: ChosenBy,
    pub bare: bool,
}

impl Source<'_> {
    /// Add the remote to the configuration, and fetch everything from it.
    pub(super) fn receive(
        &self,
        repository: &mut Repository,
        session: &Session,
    ) -> RemoteResult<RefMap> {
        let name = remote_name(repository)?;
        config::write(repository, self.settings(&name))?;
        let refspecs = [self.refspec(&name)];
        let extra = vec![parse_refspec("HEAD")?];
        let received = match self.fetch(repository, &name, &refspecs, extra.clone(), session)? {
            Transferred::Done(received) => received,
            Transferred::OtherFormat(format) => {
                adopt_format(repository, format)?;
                self.fetch(repository, &name, &refspecs, extra, session)?
                    .in_this_format(repository)?
            }
        };
        Ok(received.ref_map)
    }

    /// Fetch a commit that no ref of the remote leads to.
    pub(super) fn receive_commit(
        &self,
        repository: &Repository,
        commit: ObjectId,
        session: &Session,
    ) -> RemoteResult<Received> {
        let name = remote_name(repository)?;
        let refspecs = [commit.to_string().into()];
        self.fetch(repository, &name, &refspecs, Vec::new(), session)?
            .in_this_format(repository)
    }

    fn fetch(
        &self,
        repository: &Repository,
        name: &RemoteName,
        refspecs: &[BString],
        extra_refspecs: Vec<RefSpec>,
        session: &Session,
    ) -> RemoteResult<Transferred> {
        // The configuration has no password, and this URL may have one.
        let url = repository.remote_at(self.url.inner().clone())?;
        let url = url
            .url(Direction::Fetch)
            .cloned()
            .map(RemoteUrl::from)
            .unwrap_or_else(|| self.url.clone());
        check_allowed(repository, &url, self.chosen_by)?;
        let mut remote: Remote<'_> = find_remote(repository, name)?;
        remote.replace_refspecs(refspecs, Direction::Fetch)?;
        let transfer = Transfer {
            remote: remote.with_fetch_tags(Tags::All),
            reflog: format!("clone: from {url}"),
            url,
            extra_refspecs,
            prune: false,
            into_packed_refs: true,
        };
        transfer.run(session)
    }

    /// A bare repository has the branches of the remote as its own ones. git does
    /// not write that down, so that a later fetch does not overwrite them.
    fn refspec(&self, name: &RemoteName) -> BString {
        if self.bare {
            return "+refs/heads/*:refs/heads/*".into();
        }
        format!("+refs/heads/*:refs/remotes/{name}/*").into()
    }

    fn settings<'a>(&self, name: &'a RemoteName) -> Vec<Setting<'a>> {
        let setting = |key, value| Setting {
            section: "remote",
            subsection: Some(name.as_bstr()),
            key,
            value,
        };
        let mut settings = vec![setting("url", self.url.without_password())];
        if !self.bare {
            settings.push(setting("fetch", self.refspec(name)));
        }
        settings
    }
}

/// How the user calls the remote of a clone.
pub(super) fn remote_name(repository: &Repository) -> RemoteResult<RemoteName> {
    let configured = repository
        .config_snapshot()
        .string("clone.defaultRemoteName")
        .unwrap_or_else(|| "origin".into());
    RemoteName::new(configured.as_bstr()).map_err(|error: InvalidName| {
        let problem = format!("clone.defaultRemoteName: {error}");
        gix::Error::from(Message::new(problem)).into()
    })
}

fn parse_refspec(text: &str) -> RemoteResult<RefSpec> {
    Ok(refspec::parse(text.as_bytes().as_bstr(), Operation::Fetch)?.to_owned())
}

/// Make a new repository use object ids of the kind that the remote has.
fn adopt_format(repository: &mut Repository, format: Kind) -> RemoteResult<()> {
    let settings = [
        Setting {
            section: "core",
            subsection: None,
            key: "repositoryformatversion",
            value: "1".into(),
        },
        Setting {
            section: "extensions",
            subsection: None,
            key: "objectformat",
            value: format.to_string().into(),
        },
    ];
    config::write(repository, settings)
}

#[cfg(test)]
mod tests;
