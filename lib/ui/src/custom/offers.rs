use super::Subject;
use crate::{notice::Notice, repository::Opened};
use egui::{Button, Ui};
use gitgrs_custom_action::{ActionError, Check, CustomAction};
use gitgrs_worker::{JobFailure, Spawner, Task};

/// Finds out which actions a menu has, while it is open.
pub(crate) struct Offers {
    spawner: Spawner,
    menu: Option<Menu>,
    /// What went wrong with a check.
    problem: Option<Notice>,
}

/// The menu that was drawn last.
struct Menu {
    subject: Subject,
    /// When it was drawn.
    pass: u64,
    verdicts: Vec<Verdict>,
}

enum Verdict {
    Checking(Task<Offer, Notice>),
    Known(Offer),
}

/// What a menu does with an action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Offer {
    Absent,
    /// It cannot be chosen.
    Disabled,
    Enabled,
}

pub(super) fn failure(action: &CustomAction, error: &ActionError) -> Notice {
    let title = format!("The check of “{}” could not be run", action.item.name);
    Notice::error(title, &error.to_string())
}

impl Verdict {
    /// Check an action. That takes a job if there is a command to run.
    fn of(action: &CustomAction, subject: &Subject, opened: &Opened, spawner: &Spawner) -> Self {
        if let (Check::Known(is_available), Check::Known(is_enabled)) =
            (&action.available, &action.enabled)
        {
            return Self::Known(Offer::new(*is_available, *is_enabled));
        }
        let (action, repository) = (action.clone(), opened.repository.clone());
        let values = subject.values(opened);
        Self::Checking(spawner.spawn_waiting(move |cancel, _| {
            let check = |check: &Check| {
                let result = check.run(&repository, &values, cancel);
                result.map_err(|error| failure(&action, &error))
            };
            let is_available = check(&action.available)?;
            Ok(Offer::new(
                is_available,
                is_available && check(&action.enabled)?,
            ))
        }))
    }

    /// What is known so far. Without a result, the action is shown as one that cannot be
    /// chosen yet.
    fn poll(&mut self, problem: &mut Option<Notice>) -> Offer {
        let task = match self {
            Self::Known(offer) => return *offer,
            Self::Checking(task) => task,
        };
        let offer = match task.poll() {
            None => return Offer::Disabled,
            Some(Ok(offer)) => offer,
            Some(Err(error)) => {
                *problem = Some(match error {
                    JobFailure::Failed(notice) => notice,
                    error => Notice::error("Something in gitgrs went wrong", &error),
                });
                Offer::Absent
            }
        };
        *self = Self::Known(offer);
        offer
    }
}

impl Offer {
    fn new(is_available: bool, is_enabled: bool) -> Self {
        match (is_available, is_enabled) {
            (false, _) => Self::Absent,
            (true, false) => Self::Disabled,
            (true, true) => Self::Enabled,
        }
    }
}

impl Offers {
    pub(crate) fn new(spawner: &Spawner) -> Self {
        Self {
            spawner: spawner.clone(),
            menu: None,
            problem: None,
        }
    }

    /// What went wrong with a check, once.
    pub(crate) fn take_problem(&mut self) -> Option<Notice> {
        self.problem.take()
    }

    /// What is known about each action for a subject. The checks start again whenever a menu
    /// opens, because what they look at may have changed.
    pub(super) fn of(&mut self, ui: &Ui, subject: &Subject, opened: &Opened) -> Vec<Offer> {
        let pass = ui.ctx().cumulative_pass_nr();
        let actions = opened.settings.actions.of(subject.scope());
        let menu = self.menu.take().filter(|menu| {
            let is_same = menu.subject == *subject && menu.verdicts.len() == actions.len();
            is_same && pass <= menu.pass.saturating_add(1)
        });
        let check = |action| Verdict::of(action, subject, opened, &self.spawner);
        let mut menu = menu.unwrap_or_else(|| Menu {
            subject: subject.clone(),
            pass,
            verdicts: actions.iter().map(check).collect(),
        });
        menu.pass = pass;
        let verdicts = menu.verdicts.iter_mut();
        let offers = verdicts.map(|verdict| verdict.poll(&mut self.problem));
        let offers = offers.collect();
        self.menu = Some(menu);
        offers
    }

    /// Draw the items for a subject under a line. Returns the action that was chosen.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        subject: &Subject,
        opened: &Opened,
    ) -> Option<CustomAction> {
        let offers = self.of(ui, subject, opened);
        let actions = opened.settings.actions.of(subject.scope());
        let offered = actions.iter().zip(offers);
        let offered: Vec<_> = offered
            .filter(|(_, offer)| *offer != Offer::Absent)
            .collect();
        if offered.is_empty() {
            return None;
        }
        ui.separator();
        show_items(ui, &offered).cloned()
    }
}

/// Draw the actions in the order of the configuration. A group is where its first action is.
pub(super) fn show_items<'action>(
    ui: &mut Ui,
    offered: &[(&'action CustomAction, Offer)],
) -> Option<&'action CustomAction> {
    let mut chosen = None;
    let mut groups: Vec<&str> = Vec::new();
    for (action, offer) in offered {
        let Some(group) = action.item.group.as_deref() else {
            chosen = show_item(ui, action, *offer).or(chosen);
            continue;
        };
        if groups.contains(&group) {
            continue;
        }
        groups.push(group);
        let members = offered.iter();
        let members = members.filter(|(action, _)| action.item.group.as_deref() == Some(group));
        let menu = ui.menu_button(group, |ui| {
            let chosen = members.filter_map(|(action, offer)| show_item(ui, action, *offer));
            chosen.last()
        });
        chosen = menu.inner.flatten().or(chosen);
    }
    chosen
}

fn show_item<'action>(
    ui: &mut Ui,
    action: &'action CustomAction,
    offer: Offer,
) -> Option<&'action CustomAction> {
    let button = ui.add_enabled(offer == Offer::Enabled, Button::new(&action.item.name));
    let button = if action.item.description.is_empty() {
        button
    } else {
        button
            .on_hover_text(&action.item.description)
            .on_disabled_hover_text(&action.item.description)
    };
    button.clicked().then_some(action)
}
