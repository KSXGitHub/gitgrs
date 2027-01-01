//! Local changes set aside as commits, in the form that `git stash` uses.

pub(crate) mod restore;
pub(crate) mod save;

pub use list::drop_stash;
pub use restore::{StashOutcome, apply_stash, pop_stash};
pub use save::save_stash;

mod list;

use crate::ChangeResult;
use gitgrs_git::{Identity, RefName, Repository, Role, Signature};

fn ref_name() -> ChangeResult<RefName> {
    Ok(RefName::new("refs/stash")?)
}

/// Who sets changes aside. They are safe even if the configuration names nobody.
fn signature(repository: &Repository) -> ChangeResult<Signature> {
    let configured = repository.signature(Role::Committer)?;
    Ok(configured.unwrap_or_else(|_| Signature {
        identity: Identity {
            name: "git".into(),
            email: "git@stash".into(),
        },
        timestamp: gix::date::Time::now_local_or_utc().into(),
    }))
}

#[cfg(test)]
mod tests;
