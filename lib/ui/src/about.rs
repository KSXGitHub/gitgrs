use crate::{
    dialog::{Dialog, Step, show_close_button},
    env::{Effect, Env, WindowCommand},
};
use egui::{Label, RichText, ScrollArea, TextStyle, Ui};
use gitgrs_worker::Task;
use std::convert::Infallible;

const HOME_PAGE: &str = "https://github.com/KSXGitHub/gitgrs";
const LICENCE: &str = include_str!("../../../LICENSE.md");
/// Who made the fonts, and under which licences.
const FONTS: &str = include_str!("about/fonts.txt");
/// In bytes.
const LINE_LENGTH: usize = 96;
const LICENCES_HEIGHT: f32 = 300.0;

/// Says what this program is, and what it is made of.
struct AboutDialog {
    /// The licences of what is built in, one line at a time.
    lines: Vec<String>,
    job: Option<Task<Vec<String>, Infallible>>,
}

pub(crate) fn show(env: &mut Env<'_>) {
    let dialog = AboutDialog {
        lines: Vec::new(),
        job: Some(env.spawner.spawn(|_, _| Ok(licences()))),
    };
    env.emit(Effect::Show(Box::new(dialog)));
}

fn licences() -> Vec<String> {
    let highlight = gitgrs_highlight::acknowledgements();
    let parts = [LICENCE, FONTS, &highlight];
    let text = parts.join("\n\n");
    text.lines().flat_map(wrap).collect()
}

/// Break a line between words so that no part is wider than the dialog.
fn wrap(line: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in line.split_inclusive(' ') {
        let used = lines.last().map(String::len).unwrap_or_default();
        if used > 0 && used.saturating_add(word.len()) > LINE_LENGTH {
            lines.push(String::new());
        }
        if let Some(last) = lines.last_mut() {
            last.push_str(word);
        }
    }
    lines
}

impl Dialog for AboutDialog {
    fn title(&self) -> String {
        "gitgrs".to_owned()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.set_width(600.0);
        if let Some(Ok(lines)) = self.job.as_mut().and_then(Task::poll) {
            self.lines = lines;
            self.job = None;
        }
        let dim = env.theme.ink.dim;
        ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
        ui.label("Shows the history of a git repository, and changes it.");
        if ui.link(HOME_PAGE).clicked() {
            env.command(WindowCommand::OpenUri(HOME_PAGE.to_owned()));
        }
        ui.label(RichText::new("Under the MIT licence, with parts under others:").color(dim));
        let height = ui.text_style_height(&TextStyle::Small);
        ui.spacing_mut().item_spacing.y = 2.0;
        ScrollArea::vertical()
            .max_height(LICENCES_HEIGHT)
            .min_scrolled_height(LICENCES_HEIGHT)
            .auto_shrink(false)
            .show_rows(ui, height, self.lines.len(), |ui, rows| {
                let lines = self.lines.get(rows).unwrap_or_default();
                for line in lines {
                    let line = RichText::new(line).small().color(dim);
                    ui.add(Label::new(line).selectable(true).truncate());
                }
            });
        ui.add_space(8.0);
        if show_close_button(ui) {
            return Step::Close;
        }
        Step::Stay
    }
}

#[cfg(test)]
mod tests;
