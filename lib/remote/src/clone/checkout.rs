use crate::{RemoteResult, Session};
use gix::{
    Repository,
    progress::Discard,
    worktree::{stack::state::attributes, state},
};

/// Write the files of the current commit into a working directory that has none,
/// and the index along with them.
pub(super) fn check_out_head(repository: &Repository, session: &Session) -> RemoteResult<()> {
    let Some(work_dir) = repository.workdir() else {
        return Ok(());
    };
    let Some(commit) = repository.head()?.try_peel_to_id()? else {
        return Ok(());
    };
    let tree = commit.object()?.peel_to_tree()?.id;
    let mut index = repository.index_from_tree(&tree)?;
    let mut options = repository.checkout_options(attributes::Source::IdMapping)?;
    options.destination_is_initially_empty = true;
    let objects = repository
        .objects
        .clone()
        .into_arc()
        .map_err(gix::Error::from_error)?;
    state::checkout(
        &mut index,
        work_dir,
        objects,
        &Discard,
        &Discard,
        session.cancel.flag(),
        options,
    )?;
    session.check_cancelled()?;
    index.write(gix::index::write::Options::default(), Default::default())?;
    Ok(())
}
