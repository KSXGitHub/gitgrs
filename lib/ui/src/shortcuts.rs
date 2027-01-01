use crate::{
    dialog::{Dialog, Step, show_close_button},
    env::{Effect, Env},
    theme::Theme,
};
use egui::{Grid, RichText, ScrollArea, Ui};

const COLUMN_WIDTH: f32 = 270.0;

/// Shortcuts that work in the same place.
struct Group {
    title: &'static str,
    /// What each does, and the keys.
    shortcuts: &'static [(&'static str, &'static str)],
}

const GROUPS: &[Group] = &[
    Group {
        title: "Windows",
        shortcuts: &[
            ("New window", "Ctrl+N"),
            ("Open a repository", "Ctrl+O"),
            ("Reload", "Ctrl+R or F5"),
            ("Menu", "F10"),
            ("Preferences", "Ctrl+,"),
            ("Keyboard shortcuts", "Ctrl+?"),
            ("Show or hide the search bar", "Ctrl+F"),
            ("Close a message or a dialog", "Escape"),
            ("Close the window", "Ctrl+W"),
            ("Quit", "Ctrl+Q"),
            ("Zoom in", "Ctrl+Plus"),
            ("Zoom out", "Ctrl+Minus"),
            ("Usual size", "Ctrl+0"),
        ],
    },
    Group {
        title: "Repository",
        shortcuts: &[
            ("Back to the projects", "Alt+0"),
            ("History", "Alt+1"),
            ("Commit", "Alt+2"),
            ("Global actions", "Ctrl+Shift+A"),
        ],
    },
    Group {
        title: "History",
        shortcuts: &[
            ("Next search result", "Ctrl+G"),
            ("Previous search result", "Ctrl+Shift+G"),
            ("Changes of the commit", "Alt+D"),
            ("Files of the commit", "Alt+F"),
            ("Next change", "Alt+Down"),
            ("Previous change, or the list of commits", "Alt+Up"),
            ("First change", "Ctrl+Alt+Up"),
            ("Last change", "Ctrl+Alt+Down"),
            ("Fold every file", "Ctrl+Shift+Up"),
            ("Unfold every file", "Ctrl+Shift+Down"),
            ("Go to the branches and tags", "Alt+Left"),
            ("Go to the commits, and then to the commit", "Alt+Right"),
            ("Open or close a group or a directory", "Right and Left"),
        ],
    },
    Group {
        title: "Commit",
        shortcuts: &[
            ("Filter the files", "Ctrl+F"),
            ("Stage or unstage the selected files", "Enter or Space"),
            ("Stage the selected files", "Ctrl+S"),
            ("Unstage the selected files", "Ctrl+U"),
            ("Discard the changes of the selected files", "Ctrl+D"),
            ("Edit the selected files", "Ctrl+E"),
            ("Select every file", "Ctrl+A"),
            ("Select more files", "Shift+Up and Shift+Down"),
            ("Write the message, and then commit", "Ctrl+Enter"),
            (
                "Earlier and later messages",
                "Alt+Page Up and Alt+Page Down",
            ),
        ],
    },
    Group {
        title: "Projects",
        shortcuts: &[
            ("Search by typing", "Any letter"),
            ("Open the selected project", "Enter"),
        ],
    },
    Group {
        title: "Choosing a directory",
        shortcuts: &[
            ("Complete the path", "Tab"),
            ("Next and previous directory", "Down and Up"),
        ],
    },
];

impl Group {
    fn show(&self, ui: &mut Ui, theme: &Theme) {
        ui.label(RichText::new(self.title).color(theme.ink.on_selected));
        let grid = Grid::new(self.title).num_columns(2);
        grid.min_col_width(COLUMN_WIDTH).show(ui, |ui| {
            for (action, keys) in self.shortcuts {
                ui.label(*action);
                ui.label(RichText::new(*keys).color(theme.ink.dim));
                ui.end_row();
            }
        });
        ui.add_space(12.0);
    }
}

/// Lists the keyboard shortcuts.
struct ShortcutsDialog;

pub(crate) fn show(env: &mut Env<'_>) {
    env.emit(Effect::Show(Box::new(ShortcutsDialog)));
}

impl Dialog for ShortcutsDialog {
    fn title(&self) -> String {
        "Keyboard shortcuts".to_owned()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.set_width(500.0);
        let height = ui.ctx().content_rect().height() - 220.0;
        let area = ScrollArea::vertical().max_height(height);
        area.min_scrolled_height(height).show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 22.0;
            ui.spacing_mut().item_spacing.y = 2.0;
            for group in GROUPS {
                group.show(ui, env.theme);
            }
        });
        if show_close_button(ui) {
            return Step::Close;
        }
        Step::Stay
    }
}
