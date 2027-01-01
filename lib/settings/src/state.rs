use serde::{Deserialize, Serialize};

/// The last size of the window and of its parts, in points.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub is_maximized: bool,
    /// How much larger everything is drawn than the desktop asks for. The sizes here are
    /// those without it.
    pub zoom: f32,
    pub history_sidebar: f32,
    pub staging_sidebar: f32,
    /// The width of the details beside the list of commits.
    pub details: f32,
    /// The height of the list of commits above the details.
    pub list: f32,
    pub file_tree: f32,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1366.0,
            height: 960.0,
            is_maximized: false,
            zoom: 1.0,
            history_sidebar: 250.0,
            staging_sidebar: 315.0,
            details: 700.0,
            list: 400.0,
            file_tree: 200.0,
        }
    }
}

/// What the dialog for a commit was last told.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct CommitState {
    pub sign_off: bool,
    pub sign: bool,
    /// The size of the dialog, in points.
    pub width: f32,
    pub height: f32,
}

impl Default for CommitState {
    fn default() -> Self {
        Self {
            sign_off: false,
            sign: false,
            width: 900.0,
            height: 600.0,
        }
    }
}
