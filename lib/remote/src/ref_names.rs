use crate::RemoteResult;
use gitgrs_git::RefName;
use gix::{
    Repository,
    bstr::{BStr, BString, ByteSlice},
};
use std::collections::BTreeSet;

#[cfg(test)]
mod tests;

/// The names of the refs of a repository.
///
/// `refs/heads/topic` and `refs/heads/topic/one` exclude each other, because the first one is
/// a file where the second one needs a directory. The library does not notice that if one of
/// them is packed.
#[derive(Debug, Default)]
pub(crate) struct RefNames(BTreeSet<BString>);

impl RefNames {
    pub(crate) fn read(repository: &Repository) -> RemoteResult<Self> {
        let references = repository.references()?;
        // One that cannot be read is a file, which the library notices.
        let references = references.all()?.filter_map(Result::ok);
        let names = references.map(|reference| reference.name().as_bstr().to_owned());
        Ok(Self(names.collect()))
    }

    pub(crate) fn add(&mut self, name: &BStr) {
        self.0.insert(name.to_owned());
    }

    pub(crate) fn contains(&self, name: &BStr) -> bool {
        self.0.contains(name)
    }

    /// The ref that excludes one of this name, if there is any.
    pub(crate) fn in_the_way_of(&self, name: &BStr) -> Option<RefName> {
        let Self(names) = self;
        let above = name.find_iter("/").filter_map(|end| name.get(..end));
        let mut above = above.filter_map(|directory| names.get(directory.as_bstr()));
        let mut directory = name.to_owned();
        directory.push(b'/');
        let below = || {
            let next = names.range::<BString, _>(&directory..).next();
            next.filter(|next| next.starts_with(&directory))
        };
        let existing = above.next().or_else(below)?;
        RefName::new(existing.clone()).ok()
    }
}

/// A ref that cannot be created because of another one.
#[derive(Debug)]
pub(crate) struct Obstacle {
    pub(crate) wanted: RefName,
    pub(crate) existing: RefName,
}

impl Obstacle {
    /// Find the first of some refs to create that another ref excludes, which may be one of
    /// them.
    pub(crate) fn find<'name>(
        repository: &Repository,
        created: impl Iterator<Item = &'name RefName>,
    ) -> RemoteResult<Option<Self>> {
        let mut created = created.peekable();
        if created.peek().is_none() {
            return Ok(None);
        }
        let mut names = RefNames::read(repository)?;
        for wanted in created {
            if let Some(existing) = names.in_the_way_of(wanted.as_bstr()) {
                let wanted = wanted.clone();
                return Ok(Some(Self { wanted, existing }));
            }
            names.add(wanted.as_bstr());
        }
        Ok(None)
    }
}
