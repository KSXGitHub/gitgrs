//! What the configuration adds to the menus.

pub(crate) use global::show as show_global;
pub(crate) use offers::Offers;
pub(crate) use subject::Subject;

use crate::{
    env::{Effect, Env},
    notice::Notice,
    operation::{self, Outcome},
    output::OutputDialog,
    repository::Opened,
};
use egui::{Event, Key, KeyboardShortcut, Modifiers, Ui};
use gitgrs_custom_action::{Accelerator, ActionError, CustomAction, Finished, Values};
use gitgrs_git::Repository;
use prompt::{ask_for_consent, ask_for_input};

mod global;
mod history;
mod offers;
mod prompt;
mod subject;

/// An action that is about to run.
struct Run {
    action: CustomAction,
    subject: Subject,
    repository: Repository,
    values: Values,
}

/// Ask the user what the action has to know, and run it.
pub(crate) fn run(action: CustomAction, subject: Subject, opened: &Opened, env: &mut Env<'_>) {
    let run = Run {
        values: subject.values(opened),
        repository: opened.repository.clone(),
        action,
        subject,
    };
    if run.action.command.needs_input() {
        ask_for_input(run, env);
    } else {
        run.ask_for_consent(env);
    }
}

impl Run {
    /// Go on after the user has entered what the action asks for.
    fn with_input(self, input: &str, env: &mut Env<'_>) {
        let values = self.values.with_input(input);
        Self { values, ..self }.ask_for_consent(env);
    }

    fn ask_for_consent(self, env: &mut Env<'_>) {
        if self.action.command.needs_consent() {
            ask_for_consent(self, env);
        } else {
            self.start(env);
        }
    }

    fn start(self, env: &mut Env<'_>) {
        operation::start_program(self.action.item.name.clone(), env, move |cancel, _| {
            let command = &self.action.command;
            match command.run(&self.repository, &self.values, cancel) {
                Ok(finished) => report(&self.action, finished),
                Err(ActionError::Cancelled) => Ok(Outcome::default()),
                Err(error) => {
                    let title = format!("“{}” could not be run", self.action.item.name);
                    Err(Notice::error(title, &error))
                }
            }
        });
    }
}

/// Show what the user wants to see of a command that has ended.
fn report(action: &CustomAction, finished: Finished) -> Result<Outcome, Notice> {
    let report = &action.report;
    let is_shown = if finished.is_success {
        report.shows_output
    } else {
        report.shows_error
    };
    let failure = format!("“{}” failed", action.item.name);
    if is_shown {
        let label = if finished.is_success {
            report.label.clone()
        } else {
            format!("{failure} ({}). {}", finished.status, report.label)
        };
        let dialog = OutputDialog::new(report.title.clone(), label, &finished.output);
        return Ok(Outcome::then(|env| {
            env.emit(Effect::Show(Box::new(dialog)))
        }));
    }
    if finished.is_success {
        Ok(Outcome::done("Done."))
    } else {
        Err(Notice::error(failure, &finished.status))
    }
}

/// The action whose keys were pressed. Shift or Alt may be held down in addition, because some
/// keyboards need them for a character, unless another action has just these keys.
fn pressed<'action>(ui: &Ui, actions: &'action [CustomAction]) -> Option<&'action CustomAction> {
    let with_keys = || {
        actions.iter().filter_map(|action| {
            let accelerator = action.item.accelerator.as_ref()?;
            Some((action, shortcut(accelerator)?))
        })
    };
    let exact = with_keys().filter(|(_, keys)| is_pressed_exactly(ui, keys));
    exact
        .chain(with_keys())
        .find(|(_, keys)| ui.input_mut(|input| input.consume_shortcut(keys)))
        .map(|(action, _)| action)
}

/// Whether no other modifier is held down.
fn is_pressed_exactly(ui: &Ui, keys: &KeyboardShortcut) -> bool {
    let is_it = |event: &Event| {
        matches!(
            event,
            Event::Key { key, pressed: true, modifiers, .. }
                if *key == keys.logical_key && modifiers.matches_exact(keys.modifiers),
        )
    };
    ui.input(|input| input.events.iter().any(is_it))
}

/// Run the action whose keys are pressed, if it can be chosen from the menu too.
pub(crate) fn react_to_keys(ui: &Ui, subject: &Subject, opened: &Opened, env: &mut Env<'_>) {
    // What the user writes is no shortcut.
    if env.is_blocked || ui.ctx().text_edit_focused() {
        return;
    }
    let actions = opened.settings.actions.of(subject.scope());
    let Some(action) = pressed(ui, actions).cloned() else {
        return;
    };
    let repository = opened.repository.clone();
    let values = subject.values(opened);
    let run = Run {
        action,
        subject: subject.clone(),
        repository,
        values,
    };
    let job = env.spawner.spawn_waiting(move |cancel, _| {
        let check = |check: &gitgrs_custom_action::Check| {
            let result = check.run(&run.repository, &run.values, cancel);
            result.map_err(|error| offers::failure(&run.action, &error))
        };
        if check(&run.action.available)? && check(&run.action.enabled)? {
            Ok(Outcome::then(move |env| run.ask(env)))
        } else {
            let title = format!("“{}” is not possible now", run.action.item.name);
            Err(Notice::warning(title, &"its check has failed"))
        }
    });
    env.emit(Effect::Await(job));
}

impl Run {
    fn ask(self, env: &mut Env<'_>) {
        if self.action.command.needs_input() {
            ask_for_input(self, env);
        } else {
            self.ask_for_consent(env);
        }
    }
}

fn shortcut(accelerator: &Accelerator) -> Option<KeyboardShortcut> {
    let modifiers = Modifiers {
        alt: accelerator.alt,
        shift: accelerator.shift,
        command: accelerator.control,
        ..Modifiers::NONE
    };
    Some(KeyboardShortcut::new(
        modifiers,
        key_named(&accelerator.key)?,
    ))
}

/// The key that the desktop libraries call so. Most names are the same here.
fn key_named(name: &str) -> Option<Key> {
    let plain = name.replace('_', "").to_lowercase();
    let same = match plain.as_str() {
        "return" | "kpenter" => "enter",
        "backspace" => return Some(Key::Backspace),
        "prior" => "pageup",
        "next" => "pagedown",
        other => other,
    };
    Key::ALL
        .iter()
        .copied()
        .find(|key| key.name().replace(' ', "").to_lowercase() == same)
        .or_else(|| Key::from_name(name))
}

#[cfg(test)]
mod tests;
