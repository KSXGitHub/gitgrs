use crate::{
    Start,
    dialog::Dialog,
    notice::Notice,
    operation::{Operation, Outcome},
    theme::Theme,
    user::User,
};
use gitgrs_git::{FileVersion, RefName, Repository};
use gitgrs_remote::Credentials;
use gitgrs_settings::{Files, Preferences};
use gitgrs_worker::{Spawner, Task};
use std::{path::PathBuf, sync::Arc};

/// What the window system says about the window.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WindowInfo {
    pub is_maximized: bool,
    pub is_focused: bool,
    /// Whether the desktop prefers light text on a dark background, if it says.
    pub prefers_dark: Option<bool>,
    /// Whether nothing is to move by itself.
    pub reduces_motion: bool,
}

/// What the app asks of the window system.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WindowCommand {
    SetTitle(String),
    Minimize,
    ToggleMaximize,
    Close,
    /// Close every window.
    Quit,
    /// Move the window along with the pointer.
    BeginMove,
    ShowMenu,
    /// Open another window.
    Open(Start),
    OpenUri(String),
    /// Show a file or a directory in the program that the desktop has for it.
    OpenFile(PathBuf),
    /// Show a file among the others of its directory.
    ShowFile(PathBuf),
    /// Offer a text to the middle mouse button.
    SetPrimarySelection(String),
    /// Name the fonts that the contents of files can be shown in, with
    /// [`App::offer_text_fonts`](crate::App::offer_text_fonts).
    ListTextFonts,
    /// Show the contents of files in a font of this family, or in the one of the desktop.
    UseTextFont(Option<String>),
}

/// What a view asks to have done outside of it once the frame is drawn.
pub(crate) enum Effect {
    Window(WindowCommand),
    /// Show a message under the header bar.
    Report(Notice),
    /// Take back the messages about failures with this title, because it has worked since.
    Settle(&'static str),
    Show(Box<dyn Dialog>),
    /// Show how something goes that the user has started.
    Start(Operation),
    /// Go on with the outcome of a job that is too short to be shown.
    Await(Task<Outcome, Notice>),
    ShowProjects,
    /// Open the repository at a path, in this window.
    Open(PathBuf),
    /// Open the repository that holds a directory, in this window.
    OpenAround(PathBuf),
    /// Show the dialog for the name and the e-mail address, of the open repository if there
    /// is one.
    ShowAuthorDetails,
    Reload,
    /// Stay at a ref that is about to have the second name in place of the first.
    FollowRename([RefName; 2]),
    CopyText(String),
    /// Write a file to a temporary place and open it with the program that the desktop has
    /// for it.
    OpenVersion(Repository, FileVersion),
}

/// What a view needs while it draws a frame.
pub(crate) struct Env<'frame> {
    pub(crate) theme: &'frame Theme,
    pub(crate) preferences: &'frame Preferences,
    pub(crate) files: &'frame Arc<Files>,
    pub(crate) user: &'frame Arc<User>,
    pub(crate) spawner: &'frame Spawner,
    /// Runs what takes long and nobody waits for.
    pub(crate) background: &'frame Spawner,
    pub(crate) credentials: &'frame Credentials,
    pub(crate) window: WindowInfo,
    /// Whether a dialog is open, so that the keys are not for what is under it.
    pub(crate) is_blocked: bool,
    pub(crate) effects: &'frame mut Vec<Effect>,
}

impl Env<'_> {
    pub(crate) fn emit(&mut self, effect: Effect) {
        self.effects.push(effect);
    }

    pub(crate) fn command(&mut self, command: WindowCommand) {
        self.emit(Effect::Window(command));
    }

    pub(crate) fn report(&mut self, notice: Notice) {
        self.emit(Effect::Report(notice));
    }
}
