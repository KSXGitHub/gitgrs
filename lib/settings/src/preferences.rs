use crate::{Bounded, StoredPath};
use serde::{Deserialize, Serialize};

/// What the preferences window and the options of the diff change.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Preferences {
    pub general: GeneralPreferences,
    pub interface: InterfacePreferences,
    pub history: HistoryPreferences,
    pub commit: CommitPreferences,
    pub diff: DiffPreferences,
    pub staging: StagingPreferences,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct GeneralPreferences {
    /// The visible columns of the list of commits, in order.
    pub columns: Vec<Column>,
    pub show_column_headers: bool,
    /// The folder that clones go to, unless it is the home directory.
    pub clone_directory: Option<StoredPath>,
    /// Switch to a branch after creating it.
    pub check_out_created_branch: bool,
    /// Use Wayland where the desktop offers X11 as well.
    pub prefer_wayland: bool,
}

/// A column of the list of commits.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Column {
    Id,
    /// The graph, the labels and the subject.
    Subject,
    Author,
    AuthorName,
    AuthorEmail,
    AuthorDate,
    Committer,
    CommitterName,
    CommitterEmail,
    CommitterDate,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct InterfacePreferences {
    pub start_with: Activity,
    pub orientation: Orientation,
    pub theme: ThemeChoice,
    /// Fetch pictures of people from Gravatar, GitHub, GitLab and Codeberg.
    pub use_gravatar: bool,
    /// Notice what other programs do to the repository.
    pub watch_repository: bool,
    /// The family of the font for file contents, unless it is the one of the desktop.
    pub monospace_font: Option<String>,
    /// In points.
    pub monospace_size: Bounded<6, 48>,
    pub highlight_syntax: bool,
    /// The names of the colour schemes for file contents.
    pub light_scheme: String,
    pub dark_scheme: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Activity {
    #[default]
    History,
    Commit,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    /// The details between the sidebar and the list of commits.
    #[default]
    Horizontal,
    /// The list of commits above the details.
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeChoice {
    /// What the desktop prefers.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextDiffMode {
    #[default]
    Unified,
    Split,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct HistoryPreferences {
    pub default_selection: DefaultSelection,
    pub ref_order: RefOrder,
    /// Put branches whose names are the same up to the first slash under one header.
    pub group_branches: bool,
    /// Select the upstream of a local branch along with it.
    pub show_upstream: bool,
    /// Hide what is neither a branch nor a tag.
    pub hide_unknown_refs: bool,
    /// End the line to a parent that is far away.
    pub collapse_lanes: bool,
    /// 0 to do that early, 4 to do it late.
    pub collapse_patience: Bounded<0, 4>,
    pub topological_order: bool,
    /// Keep the history of the current branch in the first lane.
    pub mainline_head: bool,
}

/// What the history shows at first.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DefaultSelection {
    #[default]
    CurrentBranch,
    AllBranches,
    AllCommits,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RefOrder {
    #[default]
    LastActivity,
    Name,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct CommitPreferences {
    /// Set the subject apart, and mark what is past a margin.
    pub show_markup: bool,
    pub subject_margin: Margin,
    pub body_margin: Margin,
    pub check_spelling: bool,
    /// The name of a dictionary, unless the language of the desktop decides.
    pub spelling_language: Option<String>,
    /// How many messages to remember, or 0 for all.
    pub message_count: Bounded<0, 100>,
    /// For how many days.
    pub message_days: Bounded<0, 365>,
    pub date_format: String,
}

/// The column past which a line of a message counts as too long.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Margin {
    pub is_shown: bool,
    pub column: Bounded<1, 160>,
}

/// How many columns there are between two tab stops.
pub type TabWidth = Bounded<1, 16>;

/// How a diff shows text, in the history and while staging.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct DiffText {
    /// How many unchanged lines to show around a change.
    pub context_lines: Bounded<0, 12>,
    pub tab_width: TabWidth,
    pub wrap: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct DiffPreferences {
    pub text: DiffText,
    pub mode: TextDiffMode,
    pub ignore_whitespace: bool,
    pub mark_within_lines: bool,
    /// Show the lines between the changes as well.
    pub show_whole_file: bool,
    /// Show every line of a long message.
    pub show_whole_message: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct StagingPreferences {
    pub text: DiffText,
    pub mode: TextDiffMode,
}

impl Column {
    pub const ALL: [Self; 10] = [
        Self::Id,
        Self::Subject,
        Self::Author,
        Self::AuthorName,
        Self::AuthorEmail,
        Self::AuthorDate,
        Self::Committer,
        Self::CommitterName,
        Self::CommitterEmail,
        Self::CommitterDate,
    ];
}

impl Default for GeneralPreferences {
    fn default() -> Self {
        Self {
            columns: vec![
                Column::Subject,
                Column::CommitterName,
                Column::CommitterDate,
            ],
            show_column_headers: false,
            clone_directory: None,
            check_out_created_branch: true,
            prefer_wayland: false,
        }
    }
}

impl Default for InterfacePreferences {
    fn default() -> Self {
        Self {
            start_with: Activity::default(),
            orientation: Orientation::default(),
            theme: ThemeChoice::default(),
            use_gravatar: false,
            watch_repository: true,
            monospace_font: None,
            monospace_size: Bounded::new(10),
            highlight_syntax: true,
            light_scheme: "GitHub".to_owned(),
            dark_scheme: "OneHalfDark".to_owned(),
        }
    }
}

impl Default for HistoryPreferences {
    fn default() -> Self {
        Self {
            default_selection: DefaultSelection::default(),
            ref_order: RefOrder::default(),
            group_branches: true,
            show_upstream: true,
            hide_unknown_refs: false,
            collapse_lanes: true,
            collapse_patience: Bounded::new(2),
            topological_order: false,
            mainline_head: true,
        }
    }
}

impl Default for CommitPreferences {
    fn default() -> Self {
        let margin = |column| Margin {
            is_shown: true,
            column: Bounded::new(column),
        };
        Self {
            show_markup: true,
            subject_margin: margin(50),
            body_margin: margin(72),
            check_spelling: true,
            spelling_language: None,
            message_count: Bounded::new(10),
            message_days: Bounded::new(30),
            date_format: "%Y-%m-%dT%R%z".to_owned(),
        }
    }
}

impl Default for DiffText {
    fn default() -> Self {
        Self {
            context_lines: Bounded::new(3),
            tab_width: TabWidth::new(4),
            wrap: false,
        }
    }
}
