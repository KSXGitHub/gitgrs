use bstr::{BStr, BString, ByteSlice};
use gitgrs_git::{RefKind, RefName, RefSnapshot, RemoteName};
use std::collections::HashMap;

/// Where the sidebar shows a branch.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) enum Place {
    /// Among the branches of this repository.
    Here,
    Remote(RemoteName),
    /// After the remotes, since none that is configured has it.
    NoRemote,
}

/// The branches of one place whose names are the same up to the first slash.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct Group {
    place: Place,
    /// The part that the names share, with the slash.
    prefix: BString,
}

/// What a place has in the sidebar: branches on their own and groups of them.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Item<Entry> {
    Single(Entry),
    Group(Group, Vec<Entry>),
}

/// The part of a name up to the first slash, and the rest.
pub(super) fn split_prefix(name: &BStr) -> Option<(&BStr, &BStr)> {
    let slash = name.find_byte(b'/')?;
    let (prefix, rest) = name.split_at_checked(slash.saturating_add(1))?;
    Some((prefix.as_bstr(), rest.as_bstr()))
}

/// Every ref, whether or not it leads to a commit.
fn names(snapshot: &RefSnapshot) -> impl Iterator<Item = &RefName> {
    let refs = snapshot.refs.iter().map(|reference| &reference.name);
    refs.chain(snapshot.others.iter().map(|other| &other.name))
}

/// The place of a branch and what it is called there. Nothing for another ref.
fn place<'name>(name: &'name RefName, snapshot: &RefSnapshot) -> Option<(Place, &'name BStr)> {
    match name.kind() {
        RefKind::Branch => Some((Place::Here, name.short())),
        RefKind::RemoteBranch => Some(match snapshot.split_remote(name) {
            Some((remote, rest)) => (Place::Remote(remote.clone()), rest),
            None => (Place::NoRemote, name.short()),
        }),
        _ => None,
    }
}

impl Group {
    /// The group that a branch is in. Nothing if no other branch has the same prefix.
    pub(crate) fn of(name: &RefName, snapshot: &RefSnapshot) -> Option<Self> {
        let (place, name) = place(name, snapshot)?;
        let (prefix, _) = split_prefix(name)?;
        let prefix = prefix.to_owned();
        Some(Self { place, prefix }).filter(|group| group.exists(snapshot))
    }

    pub(crate) fn exists(&self, snapshot: &RefSnapshot) -> bool {
        let names = names(snapshot).filter(|name| self.holds(name, snapshot));
        names.count() > 1
    }

    pub(crate) fn holds(&self, name: &RefName, snapshot: &RefSnapshot) -> bool {
        place(name, snapshot)
            .is_some_and(|(place, name)| place == self.place && name.starts_with(&self.prefix))
    }

    pub(crate) fn prefix(&self) -> &BStr {
        self.prefix.as_bstr()
    }
}

/// Put the branches of a place into groups. A group stands where its first branch would, and
/// its branches keep their order.
pub(super) fn group<Entry>(
    place: &Place,
    entries: Vec<Entry>,
    name: impl Fn(&Entry) -> &BStr,
) -> Vec<Item<Entry>> {
    let prefix = |entry: &Entry| split_prefix(name(entry)).map(|(prefix, _)| prefix.to_owned());
    let mut sizes = HashMap::<_, usize>::new();
    for prefix in entries.iter().filter_map(prefix) {
        let size = sizes.entry(prefix).or_default();
        *size = size.saturating_add(1);
    }
    let mut items = Vec::new();
    let mut positions = HashMap::new();
    for entry in entries {
        let shared =
            prefix(&entry).filter(|prefix| sizes.get(prefix).is_some_and(|size| *size > 1));
        let Some(prefix) = shared else {
            items.push(Item::Single(entry));
            continue;
        };
        let position = *positions.entry(prefix.clone()).or_insert(items.len());
        if let Some(Item::Group(_, members)) = items.get_mut(position) {
            members.push(entry);
        } else {
            let place = place.clone();
            items.push(Item::Group(Group { place, prefix }, vec![entry]));
        }
    }
    items
}
