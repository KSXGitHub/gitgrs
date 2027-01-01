use super::{files::Section, lines::LineAction, work::Work};
use crate::{diff::show_staging_options, env::Env, widget::inside};
use egui::{Align, Button, Layout, Rect, RichText, Ui, vec2};

pub(super) const HEIGHT: f32 = 50.0;
/// In less than this the buttons are over each other.
pub(super) const LEAST_WIDTH: f32 = 440.0;
/// How much room the whole names of the buttons take.
const WIDTH_OF_NAMES: f32 = 640.0;

/// What the bar under the diff depends on.
pub(super) struct BarState<'view> {
    pub(super) section: Section,
    pub(super) has_picks: bool,
    pub(super) can_stash: bool,
    pub(super) work: &'view mut Work,
    pub(super) skips_hooks: &'view mut bool,
}

/// What was clicked in the bar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum BarAction {
    Stash,
    Lines(LineAction),
    Commit,
}

/// What can be done to the selected lines of a section, from right to left.
fn line_actions(section: Section) -> &'static [(LineAction, &'static str)] {
    match section {
        Section::Staged => &[(LineAction::Unstage, "Unstage")],
        Section::Unstaged => &[
            (LineAction::Stage, "Stage"),
            (LineAction::Discard, "Discard"),
        ],
        Section::Untracked => &[(LineAction::Stage, "Stage")],
        Section::Submodule => &[],
    }
}

impl BarState<'_> {
    pub(super) fn show(self, ui: &mut Ui, rect: Rect, env: &Env<'_>) -> Option<BarAction> {
        let theme = env.theme;
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, theme.surface.pane);
        let stroke = egui::Stroke::new(1.0, theme.surface.border);
        painter.hline(rect.x_range(), rect.top() + 0.5, stroke);
        let is_narrow = rect.width() < WIDTH_OF_NAMES;
        let mut action = None;
        let is_idle = !self.work.is_busy();
        let mut bar = inside(ui, rect.shrink2(vec2(12.0, 8.0)));
        bar.horizontal_centered(|ui| {
            let hooks = if is_narrow {
                "Skip hooks"
            } else {
                "Skip commit hooks"
            };
            ui.checkbox(self.skips_hooks, hooks);
            let stash = ui.add_enabled(self.can_stash && is_idle, Button::new("Stash"));
            if stash.clicked() {
                action = Some(BarAction::Stash);
            }
            if !self.can_stash {
                stash.on_disabled_hover_text("No file that git tracks has changed");
            }
            show_staging_options(ui, env);
            self.work.show(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = RichText::new("Commit").color(theme.ink.on_accent);
                let commit = Button::new(text).fill(theme.surface.accent);
                if ui.add_enabled(is_idle, commit).clicked() {
                    action = Some(BarAction::Commit);
                }
                ui.add_enabled_ui(self.has_picks && is_idle, |ui| {
                    let clicked = show_line_actions(ui, self.section, self.has_picks, is_narrow);
                    action = action.or(clicked.map(BarAction::Lines));
                });
            });
        });
        action
    }
}

fn show_line_actions(
    ui: &mut Ui,
    section: Section,
    has_picks: bool,
    is_narrow: bool,
) -> Option<LineAction> {
    let object = if is_narrow { "" } else { " selection" };
    let actions = line_actions(section).iter();
    actions.fold(None, |clicked, (action, verb)| {
        let button = ui.button(format!("{verb}{object}"));
        let button = if has_picks {
            button
        } else {
            button.on_disabled_hover_text("Select lines of the changes first")
        };
        clicked.or(button.clicked().then_some(*action))
    })
}
