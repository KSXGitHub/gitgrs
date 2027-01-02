pub(crate) use group::Group;

use bstr::BStr;
use gitgrs_git::{
    CommitId, Divergence, Head, OtherTarget, RefKind, RefName, RefSnapshot, RemoteName,
};
use gitgrs_settings::RefOrder;
use gitgrs_text::spell_controls;
use group::{Item, Place, group, split_prefix};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

mod group;

/// What a row of the sidebar stands for.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) enum RowKey {
    #[default]
    AllCommits,
    Section(Section),
    Remote(RemoteName),
    Group(Group),
    /// A commit that is checked out without a branch.
    DetachedHead,
    Ref(RefName),
    /// The place of a stash in the list changes with every other one that comes or goes.
    Stash(CommitId),
}

impl RowKey {
    /// What to say in the place of its commits if there are none.
    pub(crate) fn says_it_is_empty(&self) -> Option<&'static str> {
        match self {
            Self::Section(section) => Some(section.says_it_is_empty()),
            Self::Remote(_) => Some("Nothing has been fetched from this remote yet"),
            Self::Group(_) => Some("The branches of this group lead to no commit"),
            Self::Ref(_) => Some("This leads to no commit"),
            Self::AllCommits | Self::DetachedHead | Self::Stash(_) => None,
        }
    }
}

/// A header with rows under it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Section {
    Branches,
    Remotes,
    Tags,
    Stashes,
}

impl Section {
    /// What to say in the place of its commits if there are none.
    fn says_it_is_empty(self) -> &'static str {
        match self {
            Self::Branches => "There are no branches",
            Self::Remotes => "There are no branches of a remote",
            Self::Tags => "There are no tags",
            Self::Stashes => "Nothing is stashed",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Row {
    pub(crate) key: RowKey,
    pub(crate) label: String,
    /// What there is to say about it while the pointer is over it.
    pub(crate) hint: Option<String>,
    /// How many branches are in a group.
    pub(crate) count: Option<usize>,
    /// How many headers it is under.
    pub(crate) depth: u8,
    /// Whether the rows under a header are shown. Nothing for a row that is no header.
    pub(crate) is_open: Option<bool>,
    pub(crate) mark: Option<Mark>,
}

/// What is special about a row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mark {
    /// This is the branch that is checked out, or the remote that is the main one.
    Chosen,
    /// This ref does not lead to what it should.
    Broken,
}

/// How to arrange the rows.
#[derive(Clone, Debug)]
pub(crate) struct Arrangement {
    pub(crate) order: RefOrder,
    pub(crate) hide_unknown: bool,
    /// Whether branches with the same prefix are under a header of their own.
    pub(crate) has_groups: bool,
    pub(crate) main_remote: Option<RemoteName>,
    pub(crate) open: HashSet<RowKey>,
}

impl Section {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Branches => "Branches",
            Self::Remotes => "Remotes",
            Self::Tags => "Tags",
            Self::Stashes => "Stash",
        }
    }
}

/// A ref to make a row of.
struct RefEntry<'snapshot> {
    name: &'snapshot RefName,
    last_activity: Option<i64>,
    /// What it leads to, if that is no commit.
    target: Option<&'snapshot OtherTarget>,
}

/// What a branch is called in its place, such as `main` in a remote, and the branch.
type Branch<'snapshot> = (&'snapshot BStr, RefEntry<'snapshot>);

/// Collects the rows from top to bottom.
struct Builder<'snapshot> {
    snapshot: &'snapshot RefSnapshot,
    arrangement: &'snapshot Arrangement,
    rows: Vec<Row>,
}

/// The rows of the sidebar, without those under a closed header.
pub(crate) fn rows(snapshot: &RefSnapshot, arrangement: &Arrangement) -> Vec<Row> {
    let mut builder = Builder {
        snapshot,
        arrangement,
        rows: Vec::new(),
    };
    builder.leaf(RowKey::AllCommits, "All commits".to_owned(), 0);
    if !arrangement.hide_unknown {
        builder.refs(RefKind::Other, 0);
    }
    builder.branches();
    builder.remotes();
    builder.section(Section::Tags, |builder| builder.refs(RefKind::Tag, 1));
    builder.section(Section::Stashes, |builder| {
        for stash in &builder.snapshot.stashes {
            builder.rows.push(Row {
                key: RowKey::Stash(stash.commit),
                label: format!("stash@{{{}}}", stash.index),
                hint: Some(stash.message.clone()),
                count: None,
                depth: 1,
                is_open: None,
                mark: None,
            });
        }
    });
    builder.rows
}

impl<'snapshot> Builder<'snapshot> {
    fn leaf(&mut self, key: RowKey, label: String, depth: u8) {
        self.rows.push(Row {
            key,
            label,
            hint: None,
            count: None,
            depth,
            is_open: None,
            mark: None,
        });
    }

    /// Add a header, and if it is open what `add` puts under it. Returns the header.
    fn header(&mut self, header: Row, add: impl FnOnce(&mut Self)) {
        let is_open = self.arrangement.open.contains(&header.key);
        self.rows.push(Row {
            is_open: Some(is_open),
            ..header
        });
        if is_open {
            add(self);
        }
    }

    fn section(&mut self, section: Section, add: impl FnOnce(&mut Self)) {
        let header = Row {
            key: RowKey::Section(section),
            label: section.name().to_owned(),
            hint: None,
            count: None,
            depth: 0,
            is_open: None,
            mark: None,
        };
        self.header(header, add);
    }

    fn branches(&mut self) {
        self.section(Section::Branches, |builder| {
            if matches!(builder.snapshot.head, Head::Detached(_)) {
                builder.leaf(RowKey::DetachedHead, "HEAD".to_owned(), 1);
            }
            let branches = builder.sorted(RefKind::Branch).into_iter();
            let branches = branches.map(|entry| (entry.name.short(), entry));
            builder.branches_of(&Place::Here, branches.collect(), 1);
        });
    }

    fn remotes(&mut self) {
        self.section(Section::Remotes, |builder| {
            let snapshot = builder.snapshot;
            let mut branches: HashMap<_, Vec<_>> = HashMap::new();
            let mut others = Vec::new();
            for entry in builder.sorted(RefKind::RemoteBranch) {
                match snapshot.split_remote(entry.name) {
                    Some((remote, rest)) => {
                        branches.entry(remote).or_default().push((rest, entry));
                    }
                    None => others.push((entry.name.short(), entry)),
                }
            }
            for remote in sorted_remotes(snapshot) {
                let branches = branches.remove(remote).unwrap_or_default();
                builder.remote(remote, branches);
            }
            // Of another program, or of a remote that is no longer configured.
            builder.branches_of(&Place::NoRemote, others, 1);
        });
    }

    fn remote(&mut self, remote: &RemoteName, branches: Vec<Branch<'snapshot>>) {
        let is_main = self.arrangement.main_remote.as_ref() == Some(remote);
        let header = Row {
            label: label(remote.as_bstr()),
            hint: None,
            count: None,
            depth: 1,
            is_open: None,
            mark: is_main.then_some(Mark::Chosen),
            key: RowKey::Remote(remote.clone()),
        };
        self.header(header, |builder| {
            builder.branches_of(&Place::Remote(remote.clone()), branches, 2);
        });
    }

    /// Add the branches of one place, in groups if the user wants that.
    fn branches_of(&mut self, place: &Place, branches: Vec<Branch<'snapshot>>, depth: u8) {
        let items = if self.arrangement.has_groups {
            group(place, branches, |(name, _)| name)
        } else {
            branches.into_iter().map(Item::Single).collect()
        };
        for item in items {
            match item {
                Item::Single((name, entry)) => self.reference(&entry, label(name), None, depth),
                Item::Group(group, members) => self.group(group, &members, depth),
            }
        }
    }

    fn group(&mut self, group: Group, members: &[Branch<'_>], depth: u8) {
        let prefix = label(group.prefix());
        let key = RowKey::Group(group);
        let mut names = members.iter().map(|(_, entry)| entry.name);
        // Under an open header the branch itself has the mark.
        let is_hidden = !self.arrangement.open.contains(&key);
        let holds_head = is_hidden && names.any(|name| self.is_checked_out(name));
        let header = Row {
            key,
            label: prefix,
            hint: None,
            count: Some(members.len()),
            depth,
            is_open: None,
            mark: holds_head.then_some(Mark::Chosen),
        };
        self.header(header, |builder| {
            for (name, entry) in members {
                let rest = split_prefix(name).map(|(_, rest)| rest).unwrap_or(name);
                let depth = depth.saturating_add(1);
                builder.reference(entry, label(rest), Some(label(name)), depth);
            }
        });
    }

    fn is_checked_out(&self, name: &RefName) -> bool {
        let branch = name.branch();
        branch.is_some() && branch.as_ref() == self.snapshot.head.branch()
    }

    fn refs(&mut self, kind: RefKind, depth: u8) {
        for entry in self.sorted(kind) {
            self.reference(&entry, label(entry.name.short()), None, depth);
        }
    }

    /// Add a ref. `whole` is its name if the label is only a part of that.
    fn reference(&mut self, entry: &RefEntry<'_>, label: String, whole: Option<String>, depth: u8) {
        let is_checked_out = self.is_checked_out(entry.name);
        let (problem, is_broken) = match entry.target {
            None => (None, false),
            Some(OtherTarget::File(id)) => (Some(format!("Points at the file {id}")), false),
            Some(OtherTarget::Directory(id)) => {
                (Some(format!("Points at the directory {id}")), false)
            }
            Some(OtherTarget::Broken(reason)) => {
                (Some(format!("This leads to no commit: {reason}")), true)
            }
            Some(OtherTarget::Damaged(reason)) => (
                Some(format!("The file of this ref is damaged: {reason}")),
                true,
            ),
        };
        let mark = if is_broken {
            Some(Mark::Broken)
        } else {
            is_checked_out.then_some(Mark::Chosen)
        };
        let hints = [whole, problem];
        self.rows.push(Row {
            key: RowKey::Ref(entry.name.clone()),
            label,
            hint: hints
                .into_iter()
                .flatten()
                .reduce(|one, other| format!("{one}\n{other}")),
            count: None,
            depth,
            is_open: None,
            mark,
        });
    }

    fn sorted(&self, kind: RefKind) -> Vec<RefEntry<'snapshot>> {
        let refs = self.snapshot.refs.iter().map(|reference| RefEntry {
            name: &reference.name,
            last_activity: reference.last_activity,
            target: None,
        });
        let others = self.snapshot.others.iter().map(|other| RefEntry {
            name: &other.name,
            last_activity: None,
            target: Some(&other.target),
        });
        let refs = refs.chain(others);
        let mut refs: Vec<_> = refs.filter(|entry| entry.name.kind() == kind).collect();
        refs.sort_by_cached_key(|entry| name_key(entry.name));
        if self.arrangement.order == RefOrder::LastActivity {
            refs.sort_by_key(|entry| Reverse(entry.last_activity));
        }
        refs
    }
}

/// A name as a row shows it.
fn label(name: &BStr) -> String {
    spell_controls(&name.to_string()).into_owned()
}

/// Names without a slash come first, and the case does not count unless nothing else differs.
fn name_key(name: &RefName) -> (bool, String, RefName) {
    let short = name.short().to_string();
    let slashes = short.matches('/').count();
    // That of a remote branch begins with the name of the remote.
    let has_slash = slashes > usize::from(name.kind() == RefKind::RemoteBranch);
    (has_slash, short.to_lowercase(), name.clone())
}

fn sorted_remotes(snapshot: &RefSnapshot) -> Vec<&RemoteName> {
    let mut remotes: Vec<_> = snapshot.remotes.iter().collect();
    remotes.sort_by_cached_key(|remote| remote.to_string().to_lowercase());
    remotes
}

/// Where the history of a row starts, each commit once.
pub(crate) fn tips(snapshot: &RefSnapshot, key: &RowKey, with_upstream: bool) -> Vec<CommitId> {
    let head = || snapshot.head.commit().into_iter().collect();
    let of_kind =
        |kind: RefKind| ref_tips(snapshot, with_upstream, move |name| name.kind() == kind);
    let stashes = || -> Vec<_> {
        let stashes = snapshot.stashes.iter();
        stashes.map(|stash| stash.commit).collect()
    };
    let tips = match key {
        RowKey::AllCommits => {
            let refs = ref_tips(snapshot, false, |_| true);
            [head(), refs, stashes()].concat()
        }
        RowKey::Section(Section::Branches) => of_kind(RefKind::Branch),
        RowKey::Section(Section::Remotes) => of_kind(RefKind::RemoteBranch),
        RowKey::Section(Section::Tags) => of_kind(RefKind::Tag),
        RowKey::Section(Section::Stashes) => stashes(),
        RowKey::Remote(remote) => ref_tips(snapshot, false, |name| {
            snapshot
                .split_remote(name)
                .is_some_and(|(owner, _)| owner == remote)
        }),
        RowKey::Group(group) => {
            ref_tips(snapshot, with_upstream, |name| group.holds(name, snapshot))
        }
        RowKey::DetachedHead => head(),
        RowKey::Ref(name) => ref_tips(snapshot, with_upstream, |other| other == name),
        RowKey::Stash(commit) => vec![*commit],
    };
    let mut seen = HashSet::new();
    tips.into_iter().filter(|tip| seen.insert(*tip)).collect()
}

/// What some refs point at, and along with each what its upstream points at.
fn ref_tips(
    snapshot: &RefSnapshot,
    with_upstream: bool,
    is_wanted: impl Fn(&RefName) -> bool,
) -> Vec<CommitId> {
    let refs = snapshot.refs.iter();
    let by_name: HashMap<_, _> = refs
        .map(|reference| (&reference.name, reference.commit))
        .collect();
    let mut tips = Vec::new();
    for reference in &snapshot.refs {
        if is_wanted(&reference.name) {
            let upstream = reference.upstream.as_ref().filter(|_| with_upstream);
            tips.push(reference.commit);
            tips.extend(upstream.and_then(|upstream| by_name.get(upstream)));
        }
    }
    tips
}

/// What to say beside a branch that differs from its upstream.
pub(crate) fn divergence_text(divergence: Divergence) -> Option<String> {
    match (divergence.ahead, divergence.behind) {
        (0, 0) => None,
        (ahead, 0) => Some(format!("{ahead} ahead")),
        (0, behind) => Some(format!("{behind} behind")),
        (ahead, behind) => Some(format!("{ahead} ahead, {behind} behind")),
    }
}

#[cfg(test)]
mod tests;
