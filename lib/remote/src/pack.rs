use crate::{
    RemoteError, RemoteResult, Session,
    objects::{Selection, without_replacements},
};
use gix::{Repository, error::Message, parallel::InOrderIter, progress::Discard};
use gix_pack::data::{
    Version,
    output::{
        Count,
        bytes::FromEntriesIter,
        count::PackLocation,
        entry::{
            iter_from_counts,
            iter_from_counts::{Mode, Options},
        },
    },
};
use std::io::Write;

/// How many objects are prepared at a time.
const CHUNK: usize = 100;

/// Write a pack of the selected objects. What is a delta in a pack of this
/// repository is sent as it is if its base is selected too, and everything else
/// is compressed whole.
pub(crate) fn write_pack(
    repository: &Repository,
    selection: Selection,
    output: impl Write,
    session: &Session,
) -> RemoteResult<()> {
    let count = selection.len();
    let header_count = u32::try_from(count).map_err(|_| RemoteError::Protocol {
        reason: format!("{count} objects do not fit into one pack"),
    })?;
    session.progress.set_done(0);
    session.progress.set_total(u64::from(header_count));
    let ids = selection.into_ids().collect::<Vec<_>>();
    let counts = ids
        .iter()
        .map(|id| Count {
            id: *id,
            entry_pack_location: PackLocation::NotLookedUp,
        })
        .collect();
    let mut objects = without_replacements(repository)
        .objects
        .into_inner()
        .into_arc()
        .map_err(gix::Error::from_error)?;
    objects.prevent_pack_unload();
    let entries = iter_from_counts(counts, objects, Box::new(Discard), options(repository)?)?;
    let mut ids = ids.into_iter();
    let entries = InOrderIter::from(entries).map(|entries| {
        let entries = entries?;
        let mut unreadable = entries
            .iter()
            .zip(&mut ids)
            .filter(|(entry, _)| entry.is_invalid());
        if let Some((_, id)) = unreadable.next() {
            return Err(Message::new(format!("object {id} cannot be read")).into());
        }
        session
            .progress
            .advance(u64::try_from(entries.len()).unwrap_or(u64::MAX));
        Ok(entries)
    });
    let hash = repository.object_hash();
    for written in FromEntriesIter::new(entries, output, header_count, Version::V2, hash) {
        session.check_cancelled()?;
        written?;
    }
    Ok(())
}

fn options(repository: &Repository) -> RemoteResult<Options> {
    Ok(Options {
        thread_limit: None,
        mode: Mode::PackCopyAndBaseObjects,
        allow_thin_pack: false,
        chunk_size: CHUNK,
        version: Version::V2,
        compression: repository.pack_compression()?,
    })
}
