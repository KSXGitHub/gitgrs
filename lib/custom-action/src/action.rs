use crate::{Accelerator, Template};

/// A command in a menu.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CustomAction {
    /// What the configuration calls it.
    pub id: String,
    pub item: MenuItem,
    /// Whether the menu has it.
    pub available: Check,
    /// Whether it can be chosen from the menu.
    pub enabled: Check,
    pub command: Template,
    pub input: InputPrompt,
    pub question: QuestionPrompt,
    pub report: Report,
}

/// How an action looks in a menu.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuItem {
    pub name: String,
    pub description: String,
    /// The submenu that it is in.
    pub group: Option<String>,
    pub accelerator: Option<Accelerator>,
}

/// Something that is true or false, or found out by a command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Check {
    Known(bool),
    /// It is true if the command succeeds.
    Command(Template),
}

/// What is shown once the command has ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Report {
    /// Show what a command has printed that succeeded.
    pub shows_output: bool,
    /// Show what a command has printed that failed.
    pub shows_error: bool,
    pub title: String,
    pub label: String,
}

/// Asks for what `$input` stands for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InputPrompt {
    pub title: String,
    pub label: String,
    pub confirm: String,
    pub cancel: String,
    /// What is in the field at first.
    pub text: String,
    pub placeholder: String,
    /// Leave the field without the focus, which would hide the placeholder in some toolkits.
    pub shows_placeholder: bool,
    pub history: InputHistory,
}

/// Where the earlier inputs are.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum InputHistory {
    #[default]
    Forgotten,
    /// This program keeps them.
    Kept,
    /// In a file of the user, one on each line.
    File(String),
}

/// Asks for the consent that `$question` stands for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuestionPrompt {
    pub title: String,
    pub message: String,
    pub confirm: String,
    pub cancel: String,
    pub level: Level,
}

/// How serious a question is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Level {
    Info,
    Warning,
    Error,
    #[default]
    Question,
}
