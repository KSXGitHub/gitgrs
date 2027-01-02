use super::{
    sidebar::{Arrangement, Group, Row, RowKey, Section, rows},
    sidebar_view::{HEIGHT, Sidebar, SidebarAction},
};
use crate::{env::Env, repository::Opened, scroll::Scroll};
use egui::{Rect, Response, Stroke, Ui};
use gitgrs_git::{
    BranchName, Divergence, GitError, Ref, RefKind, RefName, RefSnapshot, Repository,
};
use gitgrs_settings::HistoryPreferences;
use gitgrs_viewport::Rows;
use gitgrs_worker::{Cancel, Stream};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// The rows of the sidebar and what has been done to them.
pub(crate) struct RefList {
    rows: Vec<Row>,
    selected: RowKey,
    open: HashSet<RowKey>,
    scroll: Scroll,
    divergences: HashMap<RefName, Divergence>,
    job: Option<Stream<(RefName, Divergence), GitError>>,
    /// The old and the new name of a ref that is being renamed.
    renamed: Option<[RowKey; 2]>,
    /// What the rows were arranged with.
    preferences: HistoryPreferences,
}

impl RefList {
    pub(crate) fn new(selected: RowKey, opened: &Opened, env: &Env<'_>) -> Self {
        let has_groups = env.preferences.history.group_branches;
        let head = opened.snapshot.head.branch().map(BranchName::ref_name);
        let head = head.and_then(Result::ok).map(RowKey::Ref);
        let shown = head.iter().chain([&selected]);
        let headers = shown.flat_map(|row| headers(row, opened, has_groups));
        let open = [RowKey::Section(Section::Branches)]
            .into_iter()
            .chain(headers);
        let open = open.collect();
        let mut list = Self {
            rows: Vec::new(),
            selected,
            open,
            scroll: Scroll::default(),
            divergences: HashMap::new(),
            job: None,
            renamed: None,
            preferences: env.preferences.history.clone(),
        };
        list.update(opened, env);
        list.reveal_selected();
        list
    }

    fn reveal_selected(&mut self) {
        let mut rows = self.rows.iter();
        if let Some(row) = rows.position(|row| row.key == self.selected) {
            let rows = Rows {
                count: self.rows.len(),
                height: HEIGHT,
            };
            self.scroll.reveal_row(rows, row);
        }
    }

    pub(crate) fn selected(&self) -> &RowKey {
        &self.selected
    }

    /// Keep a ref selected when it gets another name.
    pub(crate) fn follow_rename(&mut self, names: [RefName; 2]) {
        self.renamed = Some(names.map(RowKey::Ref));
    }

    /// Show the refs as they are now.
    pub(crate) fn update(&mut self, opened: &Opened, env: &Env<'_>) {
        // The renaming may not be done yet, or may have failed.
        let is_done = |[from, to]: &mut [RowKey; 2]| {
            !exists(&opened.snapshot, from) && exists(&opened.snapshot, to)
        };
        if let Some([from, to]) = self.renamed.take_if(is_done)
            && self.selected == from
        {
            let has_groups = env.preferences.history.group_branches;
            self.open.extend(headers(&to, opened, has_groups));
            self.selected = to;
        }
        let followers = followers(&opened.snapshot).into_iter();
        let followers: HashSet<_> = followers.map(|(branch, _)| &branch.name).collect();
        self.divergences.retain(|name, _| followers.contains(name));
        self.arrange(opened, env);
        let repository = opened.repository.clone();
        let snapshot = Arc::clone(&opened.snapshot);
        self.job = Some(env.spawner.stream(move |cancel, outbox| {
            compare_all(&repository, &snapshot, cancel, |item| outbox.send(item))
        }));
    }

    /// Put the rows in order again if the preferences have changed. Returns whether they have.
    pub(crate) fn follow_preferences(&mut self, opened: &Opened, env: &Env<'_>) -> bool {
        let has_changed = self.preferences != env.preferences.history;
        if has_changed {
            self.preferences.clone_from(&env.preferences.history);
            self.arrange(opened, env);
        }
        has_changed
    }

    /// Put the rows in order. What is selected stays in sight if a group has taken it in.
    fn arrange(&mut self, opened: &Opened, env: &Env<'_>) {
        let has_groups = env.preferences.history.group_branches;
        let is_gone = match &self.selected {
            RowKey::Group(_) if !has_groups => true,
            selected => !exists(&opened.snapshot, selected),
        };
        if is_gone {
            self.selected = RowKey::AllCommits;
        }
        let was_shown = self.is_shown(&self.selected);
        self.list(opened, env);
        if was_shown && !self.is_shown(&self.selected) {
            self.open
                .extend(headers(&self.selected, opened, has_groups));
            self.list(opened, env);
        }
    }

    fn is_shown(&self, key: &RowKey) -> bool {
        self.rows.iter().any(|row| row.key == *key)
    }

    fn list(&mut self, opened: &Opened, env: &Env<'_>) {
        let arrangement = Arrangement {
            order: env.preferences.history.ref_order,
            hide_unknown: env.preferences.history.hide_unknown_refs,
            has_groups: env.preferences.history.group_branches,
            main_remote: opened.settings.main_remote.clone(),
            open: self.open.clone(),
        };
        self.rows = rows(&opened.snapshot, &arrangement);
    }

    pub(crate) fn poll(&mut self) {
        if let Some(job) = &mut self.job {
            self.divergences.extend(job.drain());
            if job.poll_end().is_some() {
                self.job = None;
            }
        }
    }

    /// Draw the rows.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        opened: &Opened,
        env: &Env<'_>,
        menu: impl FnMut(&Row, &Response),
    ) -> SidebarAction {
        let sidebar = Sidebar {
            rows: &self.rows,
            selected: &self.selected,
            divergences: &self.divergences,
            theme: env.theme,
        };
        let action = sidebar.show(ui, rect, &mut self.scroll, menu);
        if self.rows.len() as f32 * HEIGHT as f32 > rect.height() {
            // Without a line, a row that is cut off looks like a mistake.
            let stroke = Stroke::new(1.0, env.theme.surface.border);
            let painter = ui.painter();
            painter.hline(rect.x_range(), rect.bottom() - 0.5, stroke);
        }
        if let Some(key) = &action.toggled {
            if !self.open.remove(key) {
                self.open.insert(key.clone());
            }
            self.list(opened, env);
        }
        if let Some(key) = &action.selected {
            self.selected.clone_from(key);
        }
        action
    }
}

/// Whether a row still stands for something.
fn exists(snapshot: &RefSnapshot, key: &RowKey) -> bool {
    match key {
        RowKey::AllCommits | RowKey::Section(_) => true,
        RowKey::Remote(name) => snapshot.remotes.contains(name),
        RowKey::Group(group) => group.exists(snapshot),
        RowKey::DetachedHead => snapshot.head.branch().is_none(),
        RowKey::Ref(name) => {
            let others = snapshot.others.iter().map(|other| &other.name);
            let refs = snapshot.refs.iter().map(|reference| &reference.name);
            refs.chain(others).any(|known| known == name)
        }
        RowKey::Stash(commit) => snapshot.stashes.iter().any(|stash| stash.commit == *commit),
    }
}

/// The headers that a row is under.
fn headers(row: &RowKey, opened: &Opened, has_groups: bool) -> Vec<RowKey> {
    let section = match row {
        RowKey::AllCommits | RowKey::Section(_) | RowKey::Group(_) => return Vec::new(),
        RowKey::DetachedHead => Section::Branches,
        RowKey::Stash(_) => Section::Stashes,
        RowKey::Remote(_) => Section::Remotes,
        RowKey::Ref(name) => match name.kind() {
            RefKind::Branch => Section::Branches,
            RefKind::Tag => Section::Tags,
            RefKind::RemoteBranch => Section::Remotes,
            RefKind::Stash | RefKind::Other => return Vec::new(),
        },
    };
    let remote = match row {
        RowKey::Ref(name) => opened.snapshot.split_remote(name),
        _ => None,
    };
    let remote = remote.map(|(remote, _)| RowKey::Remote(remote.clone()));
    let group = match row {
        RowKey::Ref(name) if has_groups => Group::of(name, &opened.snapshot),
        _ => None,
    };
    let section = Some(RowKey::Section(section));
    let headers = [section, remote, group.map(RowKey::Group)];
    headers.into_iter().flatten().collect()
}

/// Every branch whose upstream is there, along with that.
fn followers(snapshot: &RefSnapshot) -> Vec<(&Ref, &Ref)> {
    let refs = snapshot.refs.iter();
    let by_name: HashMap<_, _> = refs.map(|reference| (&reference.name, reference)).collect();
    let branches = snapshot.refs.iter();
    branches
        .filter_map(|branch| Some((branch, *by_name.get(branch.upstream.as_ref()?)?)))
        .collect()
}

/// Compare every branch with its upstream. One that cannot be compared is left out.
fn compare_all(
    repository: &Repository,
    snapshot: &RefSnapshot,
    cancel: &Cancel,
    emit: impl Fn((RefName, Divergence)),
) -> Result<(), GitError> {
    for (branch, upstream) in followers(snapshot) {
        match repository.divergence(branch.commit, upstream.commit, cancel) {
            Ok(divergence) => emit((branch.name.clone(), divergence)),
            Err(GitError::Cancelled) => return Err(GitError::Cancelled),
            Err(_) => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
