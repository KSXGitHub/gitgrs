use super::{FetchRejection, RefUpdate, RefUpdateKind, transfer::ref_name};
use crate::{RemoteResult, ref_names::RefNames};
use gix::{
    Remote,
    bstr::{BString, ByteSlice},
    refspec::{RefSpec, parse::Operation},
    remote::fetch::{RefMap, Tags, refmap::SpecIndex},
};

/// The refs that a fetch cannot create, because other ones exclude them.
pub(super) struct Obstacles(Vec<Blocked>);

struct Blocked {
    /// What the remote calls the ref.
    source: BString,
    /// Whether the ref is fetched only because of what it points at. Nobody asked for it.
    is_on_the_side: bool,
    update: RefUpdate,
}

impl Obstacles {
    pub(super) fn find(remote: &Remote<'_>, ref_map: &RefMap) -> RemoteResult<Self> {
        let mut names = RefNames::read(remote.repo())?;
        let mut blocked = Vec::new();
        for mapping in &ref_map.mappings {
            let (Some(source), Some(local)) = (mapping.remote.as_name(), &mapping.local) else {
                continue;
            };
            if names.contains(local.as_bstr()) {
                continue;
            }
            match names.in_the_way_of(local.as_bstr()) {
                Some(existing) => blocked.push(Blocked {
                    source: source.to_owned(),
                    is_on_the_side: matches!(mapping.spec_index, SpecIndex::Implicit(_))
                        && remote.fetch_tags() != Tags::All,
                    update: RefUpdate {
                        name: ref_name(local)?,
                        old: None,
                        new: mapping.remote.as_id().map(ToOwned::to_owned),
                        kind: RefUpdateKind::Rejected(FetchRejection::InTheWay(existing)),
                    },
                }),
                None => names.add(local.as_bstr()),
            }
        }
        Ok(Self(blocked))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The refspecs that keep the refs out of a fetch.
    pub(super) fn exclusions(&self) -> RemoteResult<Vec<RefSpec>> {
        let Self(blocked) = self;
        let exclusion = |one: &Blocked| {
            let mut refspec = BString::from("^");
            refspec.extend_from_slice(&one.source);
            Ok(gix::refspec::parse(refspec.as_bstr(), Operation::Fetch)
                .map_err(gix::Error::from_error)?
                .to_owned())
        };
        blocked.iter().map(exclusion).collect()
    }

    pub(super) fn updates(&self) -> impl Iterator<Item = RefUpdate> {
        let wanted = self.0.iter().filter(|one| !one.is_on_the_side);
        wanted.map(|one| one.update.clone())
    }
}
