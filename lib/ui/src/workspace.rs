use crate::{
    commit::CommitView,
    custom::{self, Subject},
    env::{Env, WindowCommand},
    history::{HistoryView, RowKey, Section},
    notice::Notice,
    repository::{Heading, Opened},
};
use bstr::{BString, ByteSlice};
use egui::{Rect, Ui};
use gitgrs_git::{GitError, Head, RefName, RefSnapshot, Repository};
use gitgrs_settings::{Activity, DefaultSelection};
use gitgrs_watch::{Watch, WatchError};
use gitgrs_worker::Task;
use std::sync::Arc;

/// An open repository and the activities on it.
pub(crate) struct Workspace {
    opened: Arc<Opened>,
    pub(crate) heading: Heading,
    activity: Activity,
    pub(crate) history: HistoryView,
    commit: CommitView,
    refresh: Option<Refresh>,
    watching: Watching,
    was_focused: bool,
}

/// Reading the repository again.
struct Refresh {
    job: Task<Opened, GitError>,
    reason: Reason,
    /// Why to read it once more, if something has changed since the job began.
    next: Option<Reason>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Reason {
    /// Another program changed a file. Most of what changes is not shown.
    Noticed,
    /// The user wants to see it, or changed something.
    AskedFor,
}

/// Whether the repository is watched for what other programs do to it.
enum Watching {
    Off,
    Starting {
        job: Task<Watch, WatchError>,
        /// Whether an earlier watch was lost, so that something can have been missed.
        is_renewed: bool,
    },
    On(Watch),
    /// What was watched is gone. There may be a repository again once one can be read.
    Lost,
    Failed,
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
    /// The same selection, but with the main branch of a remote in place of the name of the
    /// remote. It reads a file, so that only a job may call it.
    pub(crate) fn resolve(self, opened: &Opened) -> Self {
        match self {
            Self::Ref(name) if find_ref(&opened.snapshot, &name).is_none() => {
                let head = opened.repository.remote_head(name.as_bstr());
                Self::Ref(head.map(|head| head.as_bstr().to_owned()).unwrap_or(name))
            }
            other => other,
        }
    }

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
    if short == "HEAD" {
        return Some(current_branch(snapshot));
    }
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

/// Why the remotes of a repository are missing, along with everything else that its
/// configuration says.
fn distrust(repository: &Repository) -> Option<Notice> {
    if repository.is_trusted() {
        return None;
    }
    let root = repository.location().root().display().to_string();
    let text = format!(
        "Its configuration, which names the remotes, and its hooks are not used. If you trust \
         it, run this in a terminal and open it again: git config --global --add \
         safe.directory '{}'",
        root.replace('\'', r"'\''"),
    );
    let title = "This repository belongs to another user";
    Some(Notice::warning(title, &text))
}

fn is_bare(opened: &Opened) -> bool {
    opened.repository.location().work_dir.is_none()
}

/// The activity, unless it needs the working directory that a bare repository lacks.
fn possible(activity: Activity, opened: &Opened) -> Activity {
    if is_bare(opened) {
        Activity::History
    } else {
        activity
    }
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
        let heading = opened.heading(env.user);
        env.command(WindowCommand::SetTitle(heading.window.clone()));
        if let StartSelection::Ref(name) = start
            && row == RowKey::default()
        {
            let text = "All commits are shown instead.";
            env.report(Notice::warning(
                format!("There is no ref called {name}"),
                &text,
            ));
        }
        if let Some(notice) = opened.settings.complaint() {
            env.report(notice);
        }
        if let Some(notice) = distrust(&opened.repository) {
            env.report(notice);
        }
        Self {
            activity: possible(activity, &opened),
            heading,
            history: HistoryView::new(Arc::clone(&opened), row, env),
            commit: CommitView::new(Arc::clone(&opened)),
            refresh: None,
            watching: Watching::Off,
            was_focused: env.window.is_focused,
            opened,
        }
    }

    /// Read the repository again, in the background.
    pub(crate) fn refresh(&mut self, env: &Env<'_>) {
        self.read_again(env, Reason::AskedFor);
    }

    /// A job that is already reading goes on, since a steady stream of changes would otherwise
    /// keep every one from finishing.
    fn read_again(&mut self, env: &Env<'_>, reason: Reason) {
        if let Some(running) = &mut self.refresh {
            running.next = running.next.max(Some(reason));
            return;
        }
        let repository = self.opened.repository.clone();
        let job = env.spawner.spawn(move |_, _| {
            let opened = repository.reopen().and_then(Opened::read);
            opened.map_err(|error| repository.explain(error))
        });
        self.refresh = Some(Refresh {
            job,
            reason,
            next: None,
        });
    }

    pub(crate) fn poll(&mut self, env: &mut Env<'_>) {
        self.watch(env);
        let has_returned = env.window.is_focused && !self.was_focused;
        self.was_focused = env.window.is_focused;
        if has_returned {
            // Other programs change things while the window is in the background.
            self.read_again(env, Reason::Noticed);
        }
        let Some(refresh) = &mut self.refresh else {
            return;
        };
        let Some(result) = refresh.job.poll() else {
            return;
        };
        let (reason, next) = (refresh.reason, refresh.next);
        self.refresh = None;
        if let Some(next) = next {
            self.read_again(env, next);
        }
        match result {
            Ok(opened) => {
                let has_lost = matches!(self.watching, Watching::Lost);
                if reason == Reason::AskedFor || opened.differs_from(&self.opened) {
                    self.opened = Arc::new(opened);
                    self.activity = possible(self.activity, &self.opened);
                    self.heading = self.opened.heading(env.user);
                    self.history.update(Arc::clone(&self.opened), env);
                    self.commit.update(Arc::clone(&self.opened));
                } else {
                    self.commit.refresh();
                }
                if has_lost {
                    self.start_to_watch(true, env);
                }
            }
            Err(error) => {
                env.report(Notice::error("The repository could not be read", &error));
                // It can say what that means for the files.
                self.commit.refresh();
            }
        }
    }

    /// Keep a ref selected when it gets another name.
    pub(crate) fn follow_rename(&mut self, names: [RefName; 2]) {
        self.history.follow_rename(names);
    }

    pub(crate) fn activity(&self) -> Activity {
        self.activity
    }

    /// Whether there are files that could be committed.
    pub(crate) fn can_commit(&self) -> bool {
        !is_bare(&self.opened)
    }

    pub(crate) fn show_activity(&mut self, activity: Activity) {
        self.activity = possible(activity, &self.opened);
    }

    pub(crate) fn opened(&self) -> &Arc<Opened> {
        &self.opened
    }

    fn start_to_watch(&mut self, is_renewed: bool, env: &Env<'_>) {
        let location = self.opened.repository.location();
        let waker = env.spawner.waker().clone();
        let start = move |_: &_, _: &_| Watch::start(location, waker);
        self.watching = Watching::Starting {
            job: env.spawner.spawn(start),
            is_renewed,
        };
    }

    /// Notice what other programs do to the repository, if the preferences ask for it.
    fn watch(&mut self, env: &mut Env<'_>) {
        if !env.preferences.interface.watch_repository {
            self.watching = Watching::Off;
            return;
        }
        match &mut self.watching {
            Watching::Off => self.start_to_watch(false, env),
            Watching::Starting { job, is_renewed } => match job.poll() {
                Some(Ok(watch)) => {
                    let is_renewed = *is_renewed;
                    self.watching = Watching::On(watch);
                    if is_renewed {
                        self.read_again(env, Reason::Noticed);
                    }
                }
                Some(Err(error)) => {
                    self.watching = Watching::Failed;
                    let title = "Changes made by other programs will not be noticed";
                    env.report(Notice::warning(title, &error));
                }
                None => {}
            },
            Watching::On(watch) => {
                let change = watch.poll();
                if change.is_lost {
                    self.watching = Watching::Lost;
                }
                if !change.is_empty() {
                    self.read_again(env, Reason::Noticed);
                }
            }
            Watching::Lost | Watching::Failed => {}
        }
    }

    #[cfg(test)]
    pub(crate) fn is_watching(&self) -> bool {
        matches!(self.watching, Watching::On(_))
    }

    /// Whether the search bar is there, or nothing where there is nothing to search.
    pub(crate) fn is_searching(&self) -> Option<bool> {
        (self.activity == Activity::History).then(|| self.history.is_searching())
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        match self.activity {
            Activity::History => {
                self.commit.refresh();
                self.history.show(ui, rect, env);
            }
            Activity::Commit => self.commit.show(ui, rect, env),
        }
        // After the views, whose own keys come first.
        let subjects = match self.activity {
            Activity::History => Some(self.history.subjects()),
            Activity::Commit => None,
        };
        for subject in subjects.into_iter().flatten().chain([Subject::Repository]) {
            custom::react_to_keys(ui, &subject, &self.opened, env);
        }
    }
}

#[cfg(test)]
mod tests;
