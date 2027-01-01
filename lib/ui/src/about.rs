use crate::{
    dialog::{Dialog, Step, show_close_button},
    env::{Effect, Env, WindowCommand},
    theme::Theme,
};
use egui::{
    Align, Align2, Button, Layout, Rect, RichText, ScrollArea, TextStyle, Ui, UiBuilder, vec2,
};
use gitgrs_worker::Task;
use notices::{Notices, Part};

mod blocks;
mod notices;

const HOME_PAGE: &str = "https://github.com/KSXGitHub/gitgrs";
const WIDTH: f32 = 720.0;
const LIST_WIDTH: f32 = 170.0;
const GAP: f32 = 16.0;
const ROW_HEIGHT: f32 = 22.0;
const LOWEST: f32 = 200.0;
const HIGHEST: f32 = 440.0;
/// What the rest of the dialog takes, and the edge of the window around it.
const HEIGHT_OF_THE_REST: f32 = 300.0;

/// Says what this program is, and what it is made of.
struct AboutDialog {
    notices: Notices,
    rows: Vec<Row>,
    /// Which of `rows` has its licence shown.
    chosen: usize,
    job: Option<Task<Notices, toml::de::Error>>,
}

/// A row of the list.
#[derive(Clone, Copy, Debug)]
enum Row {
    Group(usize),
    Part { group: usize, part: usize },
}

pub(crate) fn show(env: &mut Env<'_>) {
    let dialog = AboutDialog {
        notices: Notices::default(),
        rows: Vec::new(),
        chosen: 0,
        job: Some(env.spawner.spawn(|_, _| Notices::load())),
    };
    env.emit(Effect::Show(Box::new(dialog)));
}

impl AboutDialog {
    fn receive(&mut self) {
        let Some(result) = self.job.as_mut().and_then(Task::poll) else {
            return;
        };
        self.job = None;
        self.notices = result.unwrap_or_default();
        self.rows = rows_of(&self.notices);
        let is_part = |row: &Row| matches!(row, Row::Part { .. });
        self.chosen = self.rows.iter().position(is_part).unwrap_or_default();
    }

    fn part(&self, row: usize) -> Option<&Part> {
        match *self.rows.get(row)? {
            Row::Group(_) => None,
            Row::Part { group, part } => self.notices.groups.get(group)?.parts.get(part),
        }
    }

    fn show_list(&mut self, ui: &mut Ui, theme: &Theme) {
        let spacing = ui.spacing_mut();
        spacing.item_spacing.y = 0.0;
        spacing.button_padding.y = 2.0;
        spacing.interact_size.y = ROW_HEIGHT;
        ScrollArea::vertical()
            .id_salt("parts")
            .auto_shrink(false)
            .show_rows(ui, ROW_HEIGHT, self.rows.len(), |ui, rows| {
                for row in rows {
                    self.show_row(ui, theme, row);
                }
            });
    }

    fn show_row(&mut self, ui: &mut Ui, theme: &Theme, row: usize) {
        if let Some(part) = self.part(row) {
            let name = RichText::new(&part.name).small();
            let button = Button::selectable(row == self.chosen, name).truncate();
            let layout = Layout::top_down_justified(Align::Min);
            if ui.with_layout(layout, |ui| ui.add(button)).inner.clicked() {
                self.chosen = row;
            }
        } else if let Some(Row::Group(group)) = self.rows.get(row)
            && let Some(group) = self.notices.groups.get(*group)
        {
            let (_, place) = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
            let font = TextStyle::Small.resolve(ui.style());
            let (position, align) = (place.left_center(), Align2::LEFT_CENTER);
            ui.painter()
                .text(position, align, &group.title, font, theme.ink.dim);
        }
    }

    fn show_chosen(&self, ui: &mut Ui, env: &mut Env<'_>) {
        let Some(part) = self.part(self.chosen) else {
            return;
        };
        ScrollArea::vertical()
            .id_salt(self.chosen)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.heading(&part.name);
                if let Some(licence) = &part.licence {
                    ui.label(RichText::new(licence).small().color(env.theme.ink.dim));
                }
                if let Some(home) = &part.home {
                    show_link(ui, env, home);
                }
                for text in self.notices.texts_of(part) {
                    ui.add_space(6.0);
                    for block in text {
                        blocks::show(ui, env.theme, block);
                    }
                }
            });
    }
}

/// A part of the dialog with a place of its own.
fn pane(ui: &mut Ui, place: Rect) -> Ui {
    let layout = Layout::top_down(Align::Min);
    ui.new_child(UiBuilder::new().max_rect(place).layout(layout))
}

fn rows_of(notices: &Notices) -> Vec<Row> {
    let mut rows = Vec::new();
    for (group, contents) in notices.groups.iter().enumerate() {
        rows.push(Row::Group(group));
        let parts = 0..contents.parts.len();
        rows.extend(parts.map(|part| Row::Part { group, part }));
    }
    rows
}

fn show_link(ui: &mut Ui, env: &mut Env<'_>, address: &str) {
    if ui.link(address).clicked() {
        env.command(WindowCommand::OpenUri(address.to_owned()));
    }
}

impl Dialog for AboutDialog {
    fn title(&self) -> String {
        "gitgrs".to_owned()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.set_width(WIDTH.min(ui.available_width()));
        self.receive();
        ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
        ui.label("Shows the history of a git repository, and changes it.");
        show_link(ui, env, HOME_PAGE);
        let dim = env.theme.ink.dim;
        ui.label(RichText::new("Under the MIT licence, with parts under others:").color(dim));
        let room = ui.ctx().content_rect().height() - HEIGHT_OF_THE_REST;
        let height = room.min(HIGHEST).max(LOWEST);
        let (_, room) = ui.allocate_space(vec2(ui.available_width(), height));
        let (list, texts) = room.split_left_right_at_x(room.left() + LIST_WIDTH);
        let texts = texts.with_min_x(texts.left() + GAP);
        self.show_list(&mut pane(ui, list), env.theme);
        self.show_chosen(&mut pane(ui, texts), env);
        if show_close_button(ui) {
            return Step::Close;
        }
        Step::Stay
    }
}

#[cfg(test)]
mod tests;
