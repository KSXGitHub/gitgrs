use crate::{
    RemoteError, RemoteResult, Session,
    objects::{missing_objects, peel},
    pack::write_pack,
    packet::{BandWriter, closed, end_message, read_message, write_line},
};
use gix::{
    ObjectId, Repository,
    bstr::{BString, ByteSlice},
    objs::Kind,
};
use gix_transport::packetline::{
    Channel, PacketLineRef,
    blocking_io::{StreamingPeekableIter, encode::delim_to_write},
};
use std::{
    collections::HashSet,
    io::{Read, Write},
};

/// The server side of a fetch, in version 2 of the protocol.
pub(super) struct UploadPack {
    pub session: Session,
    /// What the repository that fetches already has. The server of another
    /// machine negotiates this, and this one can look.
    pub client_tips: Vec<ObjectId>,
}

impl UploadPack {
    /// Answer requests until the client closes the connection.
    pub(super) fn serve(
        &self,
        repository: &Repository,
        input: impl Read,
        mut output: impl Write,
    ) -> RemoteResult<()> {
        let hash = repository.object_hash();
        for line in [
            "version 2",
            concat!("agent=gitgrs/", env!("CARGO_PKG_VERSION")),
            "ls-refs=unborn",
            "fetch=shallow",
            &format!("object-format={hash}"),
        ] {
            write_line(&mut output, line)?;
        }
        end_message(&mut output)?;
        let mut lines = StreamingPeekableIter::new(input, &[PacketLineRef::Flush], false);
        while let Some(request) = read_message(&mut lines)? {
            match request.first().map(|line| line.as_bytes()) {
                Some(b"command=ls-refs") => list_refs(repository, &request, &mut output)?,
                Some(b"command=fetch") => self.fetch(repository, &request, &mut output)?,
                _ => {
                    return Err(RemoteError::Protocol {
                        reason: "the client sent an unknown command".to_owned(),
                    });
                }
            }
            output.flush().map_err(closed)?;
        }
        Ok(())
    }

    fn fetch(
        &self,
        repository: &Repository,
        request: &[BString],
        output: &mut impl Write,
    ) -> RemoteResult<()> {
        let wanted = ids_after(request, b"want ")?;
        let offered = ids_after(request, b"have ")?;
        if !request.iter().any(|line| line == "done") {
            write_line(output, "acknowledgments")?;
            for id in offered.iter().filter(|id| repository.has_object(id)) {
                write_line(output, format!("ACK {id}"))?;
            }
            write_line(output, "ready")?;
            delim_to_write(&mut *output).map_err(closed)?;
        }
        if let Some(boundary) = repository.shallow_commits()? {
            write_line(output, "shallow-info")?;
            for id in boundary.iter() {
                write_line(output, format!("shallow {id}"))?;
            }
            delim_to_write(&mut *output).map_err(closed)?;
        }
        write_line(output, "packfile")?;
        let mut selection = missing_objects(repository, &wanted, &self.client_tips, &self.session)?;
        if request.iter().any(|line| line == "include-tag") {
            for tag in tags_of(repository, selection.commits())? {
                selection.add_tag(tag);
            }
        }
        write_pack(
            repository,
            selection,
            BandWriter {
                output: &mut *output,
                band: Channel::Data,
            },
            &Session {
                progress: gitgrs_worker::Progress::default(),
                ..self.session.clone()
            },
        )?;
        end_message(output)
    }
}

fn ids_after(request: &[BString], keyword: &[u8]) -> RemoteResult<Vec<ObjectId>> {
    request
        .iter()
        .filter_map(|line| line.strip_prefix(keyword))
        .map(ObjectId::from_hex)
        .map(|id| id.map_err(RemoteError::from))
        .collect()
}

fn list_refs(
    repository: &Repository,
    request: &[BString],
    output: &mut impl Write,
) -> RemoteResult<()> {
    let prefixes = request
        .iter()
        .filter_map(|line| line.strip_prefix(b"ref-prefix "))
        .collect::<Vec<_>>();
    let is_listed =
        |name: &[u8]| prefixes.is_empty() || prefixes.iter().any(|prefix| name.starts_with(prefix));
    if is_listed(b"HEAD") {
        list_head(repository, output)?;
    }
    for reference in repository.references()?.all()? {
        let mut reference = reference?;
        let name = reference.name().as_bstr().to_owned();
        if !is_listed(&name) {
            continue;
        }
        let mut line = name.clone();
        if let Some(target) = reference.target().try_name() {
            line.extend_from_slice(b" symref-target:");
            line.extend_from_slice(target.as_bstr());
        }
        // A symbolic ref that leads nowhere is not worth telling.
        let Ok(id) = reference.follow_to_object() else {
            continue;
        };
        let (tags, _, target) = peel(repository, id.detach())?;
        if !tags.is_empty() {
            line.extend_from_slice(format!(" peeled:{target}").as_bytes());
        }
        write_line(output, [format!("{id} ").as_bytes(), &line].concat())?;
    }
    end_message(output)
}

fn list_head(repository: &Repository, output: &mut impl Write) -> RemoteResult<()> {
    let head = repository.head()?;
    let id = head.id().map(|id| id.to_string());
    let mut line = BString::from(format!("{} HEAD", id.as_deref().unwrap_or("unborn")));
    if let Some(branch) = head.referent_name() {
        line.extend_from_slice(b" symref-target:");
        line.extend_from_slice(branch.as_bstr());
    }
    write_line(output, line)
}

/// The annotated tags that point at one of `commits`, along with the tags that
/// these point at.
fn tags_of(repository: &Repository, commits: &[ObjectId]) -> RemoteResult<HashSet<ObjectId>> {
    let commits = commits.iter().collect::<HashSet<_>>();
    let mut found = HashSet::new();
    for tag in repository.references()?.tags()? {
        let Some(id) = tag?.try_id().map(gix::Id::detach) else {
            continue;
        };
        let (tags, kind, target) = peel(repository, id)?;
        if kind == Kind::Commit && commits.contains(&target) {
            found.extend(tags);
        }
    }
    Ok(found)
}
