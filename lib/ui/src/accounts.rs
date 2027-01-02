//! The accounts that an e-mail address belongs to on the servers of the remotes.

use crate::{
    bidi::{copyable, link},
    dialog::{Dialog, Step, show_close_button},
    env::{Effect, Env, WindowCommand},
    repository::Opened,
};
use bstr::BString;
use egui::{Align, Label, Layout, RichText, ScrollArea, Spinner, TextWrapMode, Ui};
use gitgrs_forge::{Account, Forges};
use gitgrs_git::{CommitId, Contribution, Identity, RemoteName, Role};
use gitgrs_text::spell_controls;
use gitgrs_worker::{JobFailure, Spawner, Task};
use search::{Finding, Group, Proof, Search, SearchError, Server, Subject, servers};
use std::sync::Arc;

mod search;

/// How many servers are asked at once, each of them on a thread of its own.
const MOST_QUESTIONS: usize = 4;
const WIDTH: f32 = 520.0;
/// How high the list can be before it scrolls.
const HIGHEST_LIST: f32 = 360.0;

/// Lists the accounts of somebody, and asks the servers of the remotes for them while it is open.
struct AccountsDialog {
    search: Arc<Search>,
    /// Which servers there are, until that is known.
    servers: Option<Task<Vec<Group>, SearchError>>,
    inquiries: Vec<Inquiry>,
}

/// Somebody whom a commit names.
#[derive(Clone, Debug)]
pub(crate) struct Person {
    pub(crate) name: String,
    pub(crate) email: BString,
    pub(crate) commit: CommitId,
    /// What they did to the commit. Nothing if only its message names them, and then no forge
    /// says whose account it is.
    pub(crate) role: Option<Role>,
}

impl Person {
    fn contribution(&self) -> Option<Contribution> {
        let commit = self.commit;
        self.role.map(|role| Contribution { commit, role })
    }
}

/// Draw the name of who did something to a commit. If there are remotes, a click on it shows the
/// accounts that they have for the address.
pub(crate) fn show_name(
    ui: &mut Ui,
    env: &mut Env<'_>,
    opened: &Opened,
    contribution: Contribution,
    person: &Identity,
) {
    let name = spell_controls(&person.name.to_string()).into_owned();
    let prefix = match contribution.role {
        Role::Author => "",
        Role::Committer => "Committed by ",
    };
    if opened.snapshot.remotes.is_empty() || name.trim().is_empty() {
        copyable(ui, format!("{prefix}{name}"), TextWrapMode::Truncate);
        return;
    }
    ui.add(Label::new(prefix).extend());
    let response = link(ui, &name).on_hover_text("Find the accounts on the servers of the remotes");
    if response.clicked() {
        let Contribution { commit, role } = contribution;
        let person = Person {
            name,
            email: person.email.clone(),
            commit,
            role: Some(role),
        };
        show_accounts(env, opened, person);
    }
}

/// Open the dialog with the accounts of somebody.
pub(crate) fn show_accounts(env: &mut Env<'_>, opened: &Opened, person: Person) {
    let subject = Subject {
        repository: opened.repository.clone(),
        snapshot: Arc::clone(&opened.snapshot),
        person,
    };
    let dialog = AccountsDialog::new(subject, env.spawner);
    env.emit(Effect::Show(Box::new(dialog)));
}

/// An account, and where it was found.
struct Entry<'found> {
    account: &'found Account,
    /// How one of the servers knows it.
    proof: Proof,
    remotes: Vec<&'found RemoteName>,
}

/// What a server is asked, or has said.
struct Inquiry {
    group: Group,
    state: State,
}

enum State {
    Waiting,
    Asking(Task<Finding, SearchError>),
    Found {
        account: Account,
        proof: Proof,
    },
    /// There is no account to show, and why.
    Nothing(String),
}

impl AccountsDialog {
    fn new(subject: Subject, spawner: &Spawner) -> Self {
        let search = Arc::new(Search::new(subject, Forges::shared()));
        let asked = Arc::clone(&search);
        let list = move || servers(&asked.subject.repository, &asked.subject.snapshot.remotes);
        Self {
            search,
            servers: Some(spawner.spawn_waiting(move |_, _| Ok(list()))),
            inquiries: Vec::new(),
        }
    }

    fn poll(&mut self, spawner: &Spawner) {
        if let Some(found) = self.servers.as_mut().and_then(Task::poll) {
            self.servers = None;
            let groups = found.unwrap_or_default();
            self.inquiries = groups.into_iter().map(Inquiry::new).collect();
        }
        let mut free = MOST_QUESTIONS;
        for inquiry in &mut self.inquiries {
            inquiry.poll();
            if free > 0 {
                inquiry.start(&self.search, spawner);
            }
            if matches!(inquiry.state, State::Asking(_)) {
                free = free.saturating_sub(1);
            }
        }
    }

    /// The accounts, each of them once with every remote that knows it.
    fn accounts(&self) -> Vec<Entry<'_>> {
        let mut accounts = Vec::<Entry<'_>>::new();
        for inquiry in &self.inquiries {
            let State::Found { account, proof } = &inquiry.state else {
                continue;
            };
            let remotes = &inquiry.group.remotes;
            match accounts.iter_mut().find(|known| known.account == account) {
                Some(known) => known.remotes.extend(remotes),
                None => accounts.push(Entry {
                    account,
                    proof: *proof,
                    remotes: remotes.iter().collect(),
                }),
            }
        }
        accounts
    }

    fn show_list(&self, ui: &mut Ui, env: &mut Env<'_>) {
        ui.spacing_mut().item_spacing.y = 14.0;
        for entry in self.accounts() {
            entry.show(ui, env, self.search.subject.person.commit);
        }
        for inquiry in &self.inquiries {
            inquiry.show_remark(ui, env);
        }
    }
}

impl Inquiry {
    fn new(group: Group) -> Self {
        let state = match &group.server {
            Server::Website(_) => State::Waiting,
            Server::None(reason) => State::Nothing(reason.clone()),
        };
        Self { group, state }
    }

    /// Ask, if nobody has yet.
    fn start(&mut self, search: &Arc<Search>, spawner: &Spawner) {
        if let (State::Waiting, Server::Website(place)) = (&self.state, &self.group.server) {
            let (search, place) = (Arc::clone(search), place.clone());
            let remotes = self.group.remotes.clone();
            let task = spawner.spawn_waiting(move |cancel, _| search.ask(&place, &remotes, cancel));
            self.state = State::Asking(task);
        }
    }

    fn poll(&mut self) {
        let State::Asking(task) = &mut self.state else {
            return;
        };
        let Some(answer) = task.poll() else {
            return;
        };
        self.state = match answer {
            Ok(Finding::Account { account, proof }) => State::Found { account, proof },
            Ok(finding) => State::Nothing(explain(&finding, &self.group.remotes)),
            Err(JobFailure::Failed(error)) => State::Nothing(error.to_string()),
            Err(failure) => State::Nothing(failure.to_string()),
        };
    }

    /// Say what is asked, or why there is no account.
    fn show_remark(&self, ui: &mut Ui, env: &Env<'_>) {
        let server = match &self.group.server {
            Server::Website(place) => place.authority(),
            Server::None(_) => String::new(),
        };
        let remotes: Vec<_> = self.group.remotes.iter().collect();
        let title = heading(&server, &remotes);
        match &self.state {
            State::Found { .. } => {}
            State::Waiting | State::Asking(_) => {
                ui.horizontal(|ui| {
                    ui.add(Spinner::new().size(14.0));
                    ui.add(Label::new(format!("Asking {title}…")).truncate());
                });
            }
            State::Nothing(reason) => {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(Label::new(title).truncate());
                    let reason = RichText::new(reason).color(env.theme.ink.dim);
                    ui.add(Label::new(reason).selectable(true).wrap());
                });
            }
        }
    }
}

/// A server and the remotes that have a repository there.
fn heading(server: &str, remotes: &[&RemoteName]) -> String {
    let remotes: Vec<_> = remotes.iter().map(ToString::to_string).collect();
    let remotes = remotes.join(", ");
    let remotes = spell_controls(&remotes);
    if server.is_empty() {
        remotes.into_owned()
    } else {
        format!("{server} ({remotes})")
    }
}

/// Why there is no account. Nothing if there is one.
fn explain(finding: &Finding, remotes: &[RemoteName]) -> String {
    match finding {
        Finding::Account { .. } => String::new(),
        Finding::NoCommit { is_searched } => {
            let remotes: Vec<_> = remotes.iter().map(ToString::to_string).collect();
            let remotes = remotes.join(" or ");
            let remotes = spell_controls(&remotes);
            let start = format!("No commit with this email address was found on {remotes}");
            if *is_searched {
                format!("{start}, nor by the search of GitHub.")
            } else {
                format!("{start}, so gitgrs cannot ask whose it is.")
            }
        }
        Finding::NoRepository => {
            "The server has no such repository, or shows it only to people who sign in.".to_owned()
        }
        Finding::UnknownCommit(commit) => {
            let commit = commit.abbreviated();
            format!("The server does not know commit {commit}, which was fetched from it.")
        }
        Finding::Nobody(commit) => {
            let commit = commit.abbreviated();
            format!("The email address in commit {commit} belongs to no account there.")
        }
    }
}

/// How an account was found, unless the commit on screen says it.
fn remark(proof: Proof, shown: CommitId) -> Option<String> {
    match proof {
        Proof::Commit(commit) if commit == shown => None,
        Proof::Commit(commit) => Some(format!("Found by commit {}", commit.abbreviated())),
        Proof::Address => Some("Named by the email address".to_owned()),
        Proof::PublicCommit => Some("Found by a public commit on GitHub".to_owned()),
    }
}

impl Entry<'_> {
    /// Draw the account of somebody whom the commit on screen names.
    fn show(&self, ui: &mut Ui, env: &mut Env<'_>, shown: CommitId) {
        let profile = self.account.profile();
        let buttons = |ui: &mut Ui| {
            if ui.button("Copy link").clicked() {
                env.emit(Effect::CopyText(profile.to_owned()));
            }
            let open = ui.button("Open profile").on_hover_text(profile);
            if open.clicked() {
                env.command(WindowCommand::OpenUri(profile.to_owned()));
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let login = RichText::new(self.account.login.to_string()).strong();
                ui.add(Label::new(login).selectable(true).truncate());
                let mut lines = vec![heading(&self.account.host, &self.remotes)];
                lines.extend(remark(self.proof, shown));
                for text in lines {
                    let text = RichText::new(text).color(env.theme.ink.dim);
                    ui.add(Label::new(text).truncate());
                }
            });
        };
        let layout = Layout::right_to_left(Align::Center);
        ui.horizontal(|ui| ui.with_layout(layout, buttons));
    }
}

impl Dialog for AccountsDialog {
    fn title(&self) -> String {
        format!("Accounts of {}", self.search.subject.person.name)
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        self.poll(env.spawner);
        ui.set_width(WIDTH.min(ui.ctx().content_rect().width() - 120.0));
        let email = spell_controls(&self.search.subject.person.email.to_string()).into_owned();
        let remark = format!("With the email address {email}");
        ui.add(Label::new(RichText::new(remark).color(env.theme.ink.dim)).wrap());
        if self.servers.is_some() {
            ui.add(Spinner::new().size(14.0));
        }
        let area = ScrollArea::vertical().max_height(HIGHEST_LIST);
        area.show(ui, |ui| self.show_list(ui, env));
        if show_close_button(ui) {
            Step::Close
        } else {
            Step::Stay
        }
    }
}

#[cfg(test)]
mod tests;
