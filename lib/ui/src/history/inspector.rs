use super::details::Details;
use crate::{env::Env, files::FilesPanel, icon::Icon, repository::Opened, widget::switcher};
use egui::{Align, Key, KeyboardShortcut, Layout, Modifiers, Rect, Ui, UiBuilder, vec2};
use gitgrs_git::CommitId;
use gitgrs_history::SearchQuery;
use std::sync::Arc;

/// Shows what is in the selected commit.
#[derive(Default)]
pub(super) struct Inspector {
    details: Details,
    files: FilesPanel,
    panel: Panel,
}

/// What is shown about the selected commit.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Panel {
    #[default]
    Diff,
    Files,
}

const PANELS: [(Panel, Icon, &str, &str); 2] = [
    (Panel::Diff, Icon::Changes, "Changes", "Alt+D"),
    (Panel::Files, Icon::File, "Files", "Alt+F"),
];

impl Inspector {
    pub(super) fn react_to_keys(&mut self, ui: &Ui) {
        for (key, panel) in [(Key::D, Panel::Diff), (Key::F, Panel::Files)] {
            let shortcut = KeyboardShortcut::new(Modifiers::ALT, key);
            if ui.input_mut(|input| input.consume_shortcut(&shortcut)) {
                self.panel = panel;
            }
        }
        if self.panel == Panel::Diff {
            self.details.react_to_keys(ui);
        }
    }

    /// Have the keys move in what is shown.
    pub(super) fn take_focus(&self, ui: &Ui) {
        match self.panel {
            Panel::Diff => self.details.take_focus(ui),
            Panel::Files => FilesPanel::take_focus(ui),
        }
    }

    /// Draw the buttons that choose the panel in the middle of `rect`.
    pub(super) fn show_switcher(&mut self, ui: &mut Ui, rect: Rect, env: &Env<'_>) {
        let builder = UiBuilder::new()
            .max_rect(Rect::from_center_size(rect.center(), vec2(84.0, 42.0)))
            .layout(Layout::left_to_right(Align::Center));
        let chosen = switcher(&mut ui.new_child(builder), self.panel, &PANELS, env.theme);
        self.panel = chosen.unwrap_or(self.panel);
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        commit: Option<CommitId>,
        opened: &Arc<Opened>,
        query: Option<&Arc<SearchQuery>>,
        env: &mut Env<'_>,
    ) {
        ui.painter().rect_filled(rect, 0.0, env.theme.surface.pane);
        match self.panel {
            Panel::Diff => {
                self.details.select(commit, opened, env);
                self.details.show(ui, rect, opened, query, env);
            }
            Panel::Files => {
                self.files.select(commit, opened, env);
                self.files.show(ui, rect, opened, env);
            }
        }
    }
}

#[cfg(test)]
mod tests;
