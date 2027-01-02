//! The bar that chooses which commits are listed.

use crate::{
    action::set_config,
    bidi::line_field,
    env::Env,
    repository::{Opened, local_time},
};
use criteria::{Criteria, DateBound, DateKind, Dots, OPEN_END};
use egui::{Align, ComboBox, Id, Key, Label, Layout, RichText, TextEdit, Ui, vec2};
use gitgrs_git::{CommitId, Range};
use gitgrs_history::CommitFilter;
use gitgrs_text::spell_controls_in_lines;
use std::{collections::HashSet, sync::Arc};

mod criteria;

pub(super) const HEIGHT: f32 = 156.0;
/// For how many seconds a text has to stay the same before it counts.
const PAUSE: f64 = 0.5;
const LABEL_WIDTH: f32 = 76.0;
const KIND_WIDTH: f32 = 72.0;

/// Says which commits to list.
#[derive(Default)]
pub(super) struct FilterBar {
    pub(super) is_open: bool,
    criteria: Criteria,
    applied: Criteria,
    /// When to apply what has been typed.
    due: Option<f64>,
    /// What is wrong with the range.
    pub(super) problem: String,
}

impl FilterBar {
    pub(super) fn new(opened: &Opened) -> Self {
        let criteria = Criteria {
            is_kept: opened.settings.filter.is_kept,
            paths: opened.settings.filter.paths.clone().into(),
            only_labelled: opened.settings.filter.only_labelled,
            ..Criteria::default()
        };
        Self {
            applied: criteria.clone(),
            criteria,
            ..Self::default()
        }
    }

    /// Whether some commits may be left out.
    pub(super) fn is_active(&self) -> bool {
        self.applied.leaves_out()
    }

    /// The filter, given the commits that have a label.
    pub(super) fn filter(&self, labelled: impl Iterator<Item = CommitId>) -> CommitFilter {
        let now = local_time();
        let filter = self.applied.filter(&now);
        let labelled = self
            .applied
            .only_labelled
            .then(|| labelled.collect::<HashSet<_>>());
        CommitFilter {
            decorated: labelled.map(Arc::new),
            ..filter
        }
    }

    pub(super) fn range(&self) -> Option<Range> {
        self.applied.range()
    }

    pub(super) fn clear(&mut self) {
        let is_kept = self.criteria.is_kept;
        self.criteria = Criteria {
            is_kept,
            ..Criteria::default()
        };
        self.due = Some(0.0);
    }

    /// Take over what has been entered, once the user pauses. Returns whether anything is
    /// different.
    pub(super) fn apply(&mut self, ui: &Ui, opened: &Opened, env: &mut Env<'_>) -> bool {
        let now = ui.input(|input| input.time);
        let Some(due) = self.due else {
            return false;
        };
        if now < due {
            #[expect(clippy::cast_possible_truncation, reason = "it is a matter of seconds")]
            ui.ctx().request_repaint_after_secs((due - now) as f32);
            return false;
        }
        self.due = None;
        if self.applied == self.criteria {
            return false;
        }
        for (key, value) in self.criteria.configuration(&self.applied) {
            set_config(opened, key, value, env);
        }
        self.applied = self.criteria.clone();
        self.problem.clear();
        true
    }

    /// Draw the bar. `progress` is what there is to say about the filter at work.
    pub(super) fn show(&mut self, ui: &mut Ui, progress: Option<String>, env: &Env<'_>) {
        let before = self.criteria.clone();
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| self.show_paths(ui));
        ui.horizontal(|ui| self.show_dates(ui, env));
        ui.horizontal(|ui| {
            text(ui, "Author", &mut self.criteria.author, 220.0);
            text(ui, "Committer", &mut self.criteria.committer, 220.0);
        });
        ui.horizontal(|ui| self.show_range(ui, progress, env));
        if self.criteria != before {
            let now = ui.input(|input| input.time);
            let waits = self.criteria.differs_in_text(&before);
            self.due = Some(if waits { now + PAUSE } else { now });
        }
        if ui.input(|input| input.key_pressed(Key::Enter)) {
            self.due = Some(0.0);
        }
    }

    fn show_paths(&mut self, ui: &mut Ui) {
        let criteria = &mut self.criteria;
        let paths = text(ui, "Paths", &mut criteria.paths.text, 300.0);
        paths.on_hover_text("Files and directories. “:!path” leaves one out.");
        ui.checkbox(&mut criteria.only_labelled, "Only commits with a label");
        ui.checkbox(&mut criteria.is_kept, "Remember")
            .on_hover_text("Keep the paths and the labels in the configuration of the repository");
        if ui.button("Clear").clicked() {
            self.clear();
        }
    }

    fn show_dates(&mut self, ui: &mut Ui, env: &Env<'_>) {
        let now = local_time();
        let mut is_valid = true;
        for (index, DateBound { kind, text }) in self.criteria.dates.iter_mut().enumerate() {
            let label = if index == 0 { "Committed" } else { "and" };
            label_of(ui, label);
            let field = ComboBox::from_id_salt(("date", index)).width(KIND_WIDTH);
            field.selected_text(kind.name()).show_ui(ui, |ui| {
                for choice in DateKind::ALL {
                    ui.selectable_value(kind, choice, choice.name());
                }
            });
            let field = TextEdit::singleline(text)
                .id(Id::unique("date filter").with(index))
                .hint_text("2 weeks ago")
                .desired_width(140.0);
            ui.add_enabled(*kind != DateKind::None, field);
            let bound = DateBound {
                kind: *kind,
                text: text.clone(),
            };
            is_valid &= bound.seconds(&now).is_ok();
        }
        if !is_valid {
            ui.label(RichText::new("This is not a date").color(env.theme.ink.error));
        }
    }

    fn show_range(&mut self, ui: &mut Ui, progress: Option<String>, env: &Env<'_>) {
        let criteria = &mut self.criteria;
        let open_end = if criteria.range().is_some() {
            OPEN_END
        } else {
            ""
        };
        let label = label_of(ui, "Range");
        let left = line_field(ui, &mut criteria.left, Id::unique("range start"), |field| {
            field.hint_text(open_end).desired_width(140.0)
        });
        left.labelled_by(label.id);
        let field = ComboBox::from_id_salt("dots").width(KIND_WIDTH);
        field.selected_text(criteria.dots.name()).show_ui(ui, |ui| {
            for choice in Dots::ALL {
                ui.selectable_value(&mut criteria.dots, choice, choice.name());
            }
        });
        line_field(ui, &mut criteria.right, Id::unique("range end"), |field| {
            field.hint_text(open_end).desired_width(140.0)
        });
        let has_ancestor = criteria.dots == Dots::Three;
        ui.add_enabled_ui(has_ancestor, |ui| {
            ui.checkbox(&mut criteria.with_merge_bases, "Show common ancestry");
        });
        let remark = match progress {
            Some(progress) if self.problem.is_empty() => {
                RichText::new(progress).color(env.theme.ink.dim)
            }
            _ => RichText::new(spell_controls_in_lines(&self.problem)).color(env.theme.ink.error),
        };
        ui.add(Label::new(remark).truncate());
    }
}

/// Draw what is in front of a field. All of them are equally wide.
fn label_of(ui: &mut Ui, text: &str) -> egui::Response {
    let layout = Layout::left_to_right(Align::Center);
    let size = vec2(LABEL_WIDTH, ui.spacing().interact_size.y);
    let label = ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_width(LABEL_WIDTH);
        ui.label(text)
    });
    label.inner
}

/// Draw a field with its label in front of it.
fn text(ui: &mut Ui, label: &str, text: &mut String, width: f32) -> egui::Response {
    let id = Id::unique(label).with("filter");
    let label = label_of(ui, label);
    let field = line_field(ui, text, id, |field| field.desired_width(width));
    field.labelled_by(label.id)
}

#[cfg(test)]
mod tests;
