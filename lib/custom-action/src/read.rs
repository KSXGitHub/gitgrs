use crate::{
    Accelerator, Check, CustomAction, InputHistory, InputPrompt, Level, MenuItem, QuestionPrompt,
    Report, Template,
};
use derive_more::Display;
use gitgrs_git::{ConfigGroup, Repository};

/// Which menu an action is in.
#[derive(Clone, Copy, Debug, Display, Eq, PartialEq)]
#[display(rename_all = "lowercase")]
pub enum Scope {
    /// The menu of the window.
    Global,
    /// The menu of a ref.
    Reference,
    /// The menu of a commit.
    Commits,
}

/// Every action of the configuration, in the order in which it names them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CustomActions {
    pub global: Vec<CustomAction>,
    pub reference: Vec<CustomAction>,
    pub commits: Vec<CustomAction>,
    /// The names of those whose command cannot be read.
    pub broken: Vec<String>,
}

impl CustomActions {
    /// Read them from the configuration that git trusts: the files of a repository that
    /// belongs to another user are left out.
    #[must_use]
    pub fn read(repository: &Repository) -> Self {
        let mut actions = Self::default();
        for scope in [Scope::Global, Scope::Reference, Scope::Commits] {
            for group in repository.config_groups(&format!("gitg.actions.{scope}")) {
                match read(&group) {
                    Some(Ok(action)) => actions.of_mut(scope).push(action),
                    Some(Err(Broken(name))) => actions.broken.push(name),
                    None => {}
                }
            }
        }
        actions
    }

    #[must_use]
    pub fn of(&self, scope: Scope) -> &[CustomAction] {
        match scope {
            Scope::Global => &self.global,
            Scope::Reference => &self.reference,
            Scope::Commits => &self.commits,
        }
    }

    fn of_mut(&mut self, scope: Scope) -> &mut Vec<CustomAction> {
        match scope {
            Scope::Global => &mut self.global,
            Scope::Reference => &mut self.reference,
            Scope::Commits => &mut self.commits,
        }
    }
}

/// The name of an action with a quotation that does not end.
struct Broken(String);

/// Read an action. There is none without a name.
fn read(group: &ConfigGroup) -> Option<Result<CustomAction, Broken>> {
    let name = group.text("name").filter(|name| !name.trim().is_empty())?;
    let broken = |_| Broken(name.clone());
    let read = || {
        Ok(CustomAction {
            id: group.name.to_string(),
            item: read_item(group, name.clone()),
            // Gitg leaves an action out that does not say when it is there.
            available: check(group, "available", false).map_err(broken)?,
            enabled: check(group, "enabled", true).map_err(broken)?,
            command: template(group, "command").map_err(broken)?,
            input: read_input(group),
            question: read_question(group),
            report: Report {
                shows_output: group.flag("show-output").unwrap_or(false),
                shows_error: group.flag("show-error").unwrap_or(true),
                title: text_or(group, "dialog-title", "Output"),
                label: text_or(group, "dialog-label", "Results:"),
            },
        })
    };
    Some(read())
}

fn read_item(group: &ConfigGroup, name: String) -> MenuItem {
    let accelerator = group.text("shortcut");
    MenuItem {
        name,
        description: group.text("description").unwrap_or_default(),
        group: group.text("group").filter(|group| !group.is_empty()),
        accelerator: accelerator.and_then(|text| Accelerator::parse(&text)),
    }
}

fn template(group: &ConfigGroup, key: &str) -> Result<Template, crate::UnbalancedQuotes> {
    Template::parse(&group.text(key).unwrap_or_default())
}

fn check(group: &ConfigGroup, key: &str, default: bool) -> Result<Check, crate::UnbalancedQuotes> {
    if group.value(key).is_none() {
        return Ok(Check::Known(default));
    }
    match group.flag(key) {
        Some(flag) => Ok(Check::Known(flag)),
        None => template(group, key).map(Check::Command),
    }
}

fn text_or(group: &ConfigGroup, key: &str, default: &str) -> String {
    group.text(key).unwrap_or_else(|| default.to_owned())
}

fn read_input(group: &ConfigGroup) -> InputPrompt {
    InputPrompt {
        title: text_or(group, "input-title", "Input"),
        label: text_or(group, "input-label", "Value:"),
        confirm: text_or(group, "input-yes", "Ok"),
        cancel: text_or(group, "input-no", "Cancel"),
        text: text_or(group, "input-text", ""),
        placeholder: text_or(group, "input-placeholder", ""),
        shows_placeholder: group.flag("input-force-show-placeholder").unwrap_or(false),
        history: match (group.flag("input-history"), group.text("input-history")) {
            (Some(true), _) => InputHistory::Kept,
            (Some(false), _) | (None, None) => InputHistory::Forgotten,
            (None, Some(file)) => InputHistory::File(file),
        },
    }
}

fn read_question(group: &ConfigGroup) -> QuestionPrompt {
    let level = group.text("question-level").unwrap_or_default();
    QuestionPrompt {
        title: text_or(group, "question-title", "Question"),
        message: text_or(group, "question-message", "Run this command?"),
        confirm: text_or(group, "question-yes", "Ok"),
        cancel: text_or(group, "question-no", "Cancel"),
        level: match level.to_lowercase().as_str() {
            "info" => Level::Info,
            "warning" => Level::Warning,
            "error" => Level::Error,
            _ => Level::Question,
        },
    }
}

#[cfg(test)]
mod tests;
