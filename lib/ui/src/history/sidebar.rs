use gitgrs_git::{CommitId, Divergence, Head, Ref, RefKind, RefName, RefSnapshot, RemoteName};
use gitgrs_settings::RefOrder;
use gitgrs_text::spell_controls;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

/// What a row of the sidebar stands for.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) enum RowKey {
    #[default]
    AllCommits,
    Section(Section),
    Remote(RemoteName),
    /// A commit that is checked out without a branch.
    DetachedHead,
    Ref(RefName),
    Stash(usize),
}

impl RowKey {
    /// What to say in the place of its commits if there are none.
    pub(crate) fn says_it_is_empty(&self) -> Option<&'static str> {
        match self {
            Self::Section(section) => Some(section.says_it_is_empty()),
            Self::Remote(_) => Some("Nothing has been fetched from this remote yet"),
            Self::AllCommits | Self::DetachedHead | Self::Ref(_) | Self::Stash(_) => None,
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
    /// How many headers it is under.
    pub(crate) depth: u8,
    /// Whether the rows under a header are shown. Nothing for a row that is no header.
    pub(crate) is_open: Option<bool>,
    /// Whether this is the branch that is checked out, or the remote that is the main one.
    pub(crate) is_marked: bool,
}

/// How to arrange the rows.
#[derive(Clone, Debug)]
pub(crate) struct Arrangement {
    pub(crate) order: RefOrder,
    pub(crate) hide_unknown: bool,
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
                key: RowKey::Stash(stash.index),
                label: format!("stash@{{{}}}", stash.index),
                hint: Some(stash.message.clone()),
                depth: 1,
                is_open: None,
                is_marked: false,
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
            depth,
            is_open: None,
            is_marked: false,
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
            depth: 0,
            is_open: None,
            is_marked: false,
        };
        self.header(header, add);
    }

    fn branches(&mut self) {
        self.section(Section::Branches, |builder| {
            if matches!(builder.snapshot.head, Head::Detached(_)) {
                builder.leaf(RowKey::DetachedHead, "HEAD".to_owned(), 1);
            }
            builder.refs(RefKind::Branch, 1);
        });
    }

    fn remotes(&mut self) {
        self.section(Section::Remotes, |builder| {
            for remote in sorted_remotes(builder.snapshot) {
                builder.remote(remote);
            }
        });
    }

    fn remote(&mut self, remote: RemoteName) {
        let header = Row {
            label: remote.to_string(),
            hint: None,
            depth: 1,
            is_open: None,
            is_marked: self.arrangement.main_remote.as_ref() == Some(&remote),
            key: RowKey::Remote(remote.clone()),
        };
        self.header(header, |builder| {
            let refs = builder.sorted(RefKind::RemoteBranch);
            for reference in refs {
                if let Some(branch) = remote.tracked_branch(&reference.name) {
                    let key = RowKey::Ref(reference.name.clone());
                    builder.leaf(key, branch.to_string(), 2);
                }
            }
        });
    }

    fn refs(&mut self, kind: RefKind, depth: u8) {
        let checked_out = self.snapshot.head.branch();
        for reference in self.sorted(kind) {
            let branch = reference.name.branch();
            self.rows.push(Row {
                label: spell_controls(&reference.name.short().to_string()).into_owned(),
                hint: None,
                depth,
                is_open: None,
                is_marked: branch.is_some() && branch.as_ref() == checked_out,
                key: RowKey::Ref(reference.name.clone()),
            });
        }
    }

    fn sorted(&self, kind: RefKind) -> Vec<&'snapshot Ref> {
        let refs = self.snapshot.refs.iter();
        let mut refs: Vec<_> = refs
            .filter(|reference| reference.name.kind() == kind)
            .collect();
        refs.sort_by_cached_key(|reference| name_key(&reference.name));
        if self.arrangement.order == RefOrder::LastActivity {
            refs.sort_by_key(|reference| Reverse(reference.last_activity));
        }
        refs
    }
}

/// Names without a slash come first, and the case does not count unless nothing else differs.
fn name_key(name: &RefName) -> (bool, String, RefName) {
    let short = name.short().to_string();
    let slashes = short.matches('/').count();
    // That of a remote branch begins with the name of the remote.
    let has_slash = slashes > usize::from(name.kind() == RefKind::RemoteBranch);
    (has_slash, short.to_lowercase(), name.clone())
}

fn sorted_remotes(snapshot: &RefSnapshot) -> Vec<RemoteName> {
    let mut remotes = snapshot.remotes.clone();
    remotes.sort_by_cached_key(|remote| remote.to_string().to_lowercase());
    remotes
}

/// Where the history of a row starts, each commit once.
pub(crate) fn tips(snapshot: &RefSnapshot, key: &RowKey, with_upstream: bool) -> Vec<CommitId> {
    let head = || snapshot.head.commit().into_iter().collect();
    let of_kind =
        |kind: RefKind| ref_tips(snapshot, with_upstream, move |name| name.kind() == kind);
    let stashes = |index: Option<usize>| -> Vec<CommitId> {
        let stashes = snapshot.stashes.iter();
        let stashes = stashes.filter(|stash| index.is_none_or(|index| stash.index == index));
        stashes.map(|stash| stash.commit).collect()
    };
    let tips = match key {
        RowKey::AllCommits => {
            let refs = ref_tips(snapshot, false, |_| true);
            [head(), refs, stashes(None)].concat()
        }
        RowKey::Section(Section::Branches) => of_kind(RefKind::Branch),
        RowKey::Section(Section::Remotes) => of_kind(RefKind::RemoteBranch),
        RowKey::Section(Section::Tags) => of_kind(RefKind::Tag),
        RowKey::Section(Section::Stashes) => stashes(None),
        RowKey::Remote(remote) => ref_tips(snapshot, false, |name| {
            remote.tracked_branch(name).is_some()
        }),
        RowKey::DetachedHead => head(),
        RowKey::Ref(name) => ref_tips(snapshot, with_upstream, |other| other == name),
        RowKey::Stash(index) => stashes(Some(*index)),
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
