use crate::{
    env::{Env, WindowCommand},
    history::{HistoryView, RowKey, Section},
    notice::Notice,
    repository::{Heading, Opened},
};
use bstr::BString;
use egui::{Rect, Ui};
use gitgrs_git::{GitError, Head, RefName, RefSnapshot};
use gitgrs_settings::{Activity, DefaultSelection};
use gitgrs_worker::Task;
use std::sync::Arc;

/// An open repository and the activities on it.
pub(crate) struct Workspace {
    opened: Arc<Opened>,
    pub(crate) heading: Heading,
    pub(crate) activity: Activity,
    pub(crate) history: HistoryView,
    refresh: Option<Task<Opened, GitError>>,
}

/// What the sidebar of the history starts with.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum StartSelection {
    /// What the preferences say.
    #[default]
    Preferred,
    AllCommits,
    Branches,
    Remotes,
    Tags,
    /// A ref by any name that git understands.
    Ref(BString),
}

impl StartSelection {
    fn row(&self, snapshot: &RefSnapshot, preferred: DefaultSelection) -> RowKey {
        match self {
            Self::AllCommits => RowKey::AllCommits,
            Self::Branches => RowKey::Section(Section::Branches),
            Self::Remotes => RowKey::Section(Section::Remotes),
            Self::Tags => RowKey::Section(Section::Tags),
            Self::Ref(name) => find_ref(snapshot, name).unwrap_or_default(),
            Self::Preferred => match preferred {
                DefaultSelection::AllCommits => RowKey::AllCommits,
                DefaultSelection::AllBranches => RowKey::Section(Section::Branches),
                DefaultSelection::CurrentBranch => current_branch(snapshot),
            },
        }
    }
}

fn current_branch(snapshot: &RefSnapshot) -> RowKey {
    match &snapshot.head {
        Head::Branch { name, .. } => {
            let name = name.ref_name().ok();
            name.map(RowKey::Ref).unwrap_or_default()
        }
        Head::Detached(_) => RowKey::DetachedHead,
        Head::Unborn(_) | Head::Unreadable => RowKey::AllCommits,
    }
}

/// The ref that git would take a short name for.
fn find_ref(snapshot: &RefSnapshot, short: &BString) -> Option<RowKey> {
    let prefixes = ["", "refs/", "refs/tags/", "refs/heads/", "refs/remotes/"];
    let names = prefixes
        .into_iter()
        .filter_map(|prefix| RefName::new(format!("{prefix}{short}")).ok());
    let mut known = names.filter(|name| {
        let mut refs = snapshot.refs.iter();
        refs.any(|reference| reference.name == *name)
    });
    known.next().map(RowKey::Ref)
}

impl Workspace {
    pub(crate) fn new(
        opened: Opened,
        activity: Activity,
        start: &StartSelection,
        env: &mut Env<'_>,
    ) -> Self {
        let opened = Arc::new(opened);
        let preferred = env.preferences.history.default_selection;
        let row = start.row(&opened.snapshot, preferred);
        let heading = opened.heading();
        env.command(WindowCommand::SetTitle(heading.window.clone()));
        if let Some(notice) = opened.settings.complaint() {
            env.report(notice);
        }
        Self {
            activity,
            heading,
            history: HistoryView::new(Arc::clone(&opened), row, env),
            refresh: None,
            opened,
        }
    }

    /// Read the repository again, in the background.
    pub(crate) fn refresh(&mut self, env: &Env<'_>) {
        let repository = self.opened.repository.clone();
        self.refresh = Some(
            env.spawner
                .spawn(move |_, _| Opened::read(repository.reopen()?)),
        );
    }

    pub(crate) fn poll(&mut self, env: &mut Env<'_>) {
        let Some(result) = self.refresh.as_mut().and_then(Task::poll) else {
            return;
        };
        self.refresh = None;
        match result {
            Ok(opened) => {
                self.opened = Arc::new(opened);
                self.heading = self.opened.heading();
                self.history.update(Arc::clone(&self.opened), env);
            }
            Err(error) => env.report(Notice::error("The repository could not be read", &error)),
        }
    }

    /// Whether the search bar is there, or nothing where there is nothing to search.
    pub(crate) fn is_searching(&self) -> Option<bool> {
        (self.activity == Activity::History).then(|| self.history.is_searching())
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        match self.activity {
            Activity::History => self.history.show(ui, rect, env),
            Activity::Commit => {}
        }
    }
}
