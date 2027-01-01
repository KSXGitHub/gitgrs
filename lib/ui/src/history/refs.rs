use super::{
    sidebar::{Arrangement, Row, RowKey, Section, rows},
    sidebar_view::Sidebar,
};
use crate::{env::Env, repository::Opened, scroll::Scroll};
use egui::{Rect, Response, Ui};
use gitgrs_git::{Divergence, GitError, RefName, RefSnapshot, Repository};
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
}

impl RefList {
    pub(crate) fn new(selected: RowKey) -> Self {
        Self {
            rows: Vec::new(),
            selected,
            open: HashSet::from([RowKey::Section(Section::Branches)]),
            scroll: Scroll::default(),
            divergences: HashMap::new(),
            job: None,
        }
    }

    pub(crate) fn selected(&self) -> &RowKey {
        &self.selected
    }

    /// Show the refs as they are now.
    pub(crate) fn update(&mut self, opened: &Opened, env: &Env<'_>) {
        if !exists(&opened.snapshot, &self.selected) {
            self.selected = RowKey::AllCommits;
        }
        self.arrange(opened, env);
        let repository = opened.repository.clone();
        let snapshot = Arc::clone(&opened.snapshot);
        self.job = Some(env.spawner.stream(move |cancel, outbox| {
            compare_all(&repository, &snapshot, cancel, |item| outbox.send(item))
        }));
    }

    fn arrange(&mut self, opened: &Opened, env: &Env<'_>) {
        let arrangement = Arrangement {
            order: env.preferences.history.ref_order,
            hide_unknown: env.preferences.history.hide_unknown_refs,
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

    /// Draw the rows. Returns whether another one was selected.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        opened: &Opened,
        env: &Env<'_>,
        menu: impl FnMut(&Row, &Response),
    ) -> bool {
        let sidebar = Sidebar {
            rows: &self.rows,
            selected: &self.selected,
            divergences: &self.divergences,
            theme: env.theme,
        };
        let action = sidebar.show(ui, rect, &mut self.scroll, menu);
        if let Some(key) = action.toggled {
            if !self.open.remove(&key) {
                self.open.insert(key);
            }
            self.arrange(opened, env);
        }
        let is_changed = action.selected.is_some();
        self.selected = action.selected.unwrap_or_else(|| self.selected.clone());
        is_changed
    }
}

/// Whether a row still stands for something.
fn exists(snapshot: &RefSnapshot, key: &RowKey) -> bool {
    match key {
        RowKey::AllCommits | RowKey::Section(_) => true,
        RowKey::Remote(name) => snapshot.remotes.contains(name),
        RowKey::DetachedHead => snapshot.head.branch().is_none(),
        RowKey::Ref(name) => snapshot
            .refs
            .iter()
            .any(|reference| reference.name == *name),
        RowKey::Stash(index) => snapshot.stashes.iter().any(|stash| stash.index == *index),
    }
}

/// Compare every branch with its upstream.
fn compare_all(
    repository: &Repository,
    snapshot: &RefSnapshot,
    cancel: &Cancel,
    emit: impl Fn((RefName, Divergence)),
) -> Result<(), GitError> {
    for branch in &snapshot.refs {
        let upstream = branch.upstream.as_ref().and_then(|upstream| {
            let mut refs = snapshot.refs.iter();
            refs.find(|reference| reference.name == *upstream)
        });
        if let Some(upstream) = upstream {
            let divergence = repository.divergence(branch.commit, upstream.commit, cancel)?;
            emit((branch.name.clone(), divergence));
        }
    }
    Ok(())
}
