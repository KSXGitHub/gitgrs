use super::sidebar::RowKey;
use crate::{
    theme::{SMALL_TEXT_SIZE, Theme},
    widget::describe,
};
use egui::{
    Align2, Color32, FontId, Id, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    text::{LayoutJob, TextFormat},
    vec2,
};
use gitgrs_git::{CommitId, Head, RefKind, RefSnapshot};
use std::collections::HashMap;

const TEXT: Color32 = Color32::from_rgb(238, 238, 236);
const HEAD_TEXT: Color32 = Color32::from_rgb(52, 226, 226);
/// What is between two labels.
const GAP: f32 = 4.0;

/// The name of something that points at a commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Label {
    pub(crate) key: RowKey,
    kind: Kind,
    text: String,
    /// Whether this is what is checked out.
    is_head: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Branch,
    Remote,
    Tag,
    Stash,
    Other,
}

/// The labels of every commit that has one.
pub(crate) type Labels = HashMap<CommitId, Vec<Label>>;

impl Kind {
    fn colour(self) -> Color32 {
        match self {
            Self::Branch => Color32::from_rgb(0x20, 0x4a, 0x87),
            Self::Remote => Color32::from_rgb(0x4e, 0x9a, 0x06),
            Self::Tag => Color32::from_rgb(0xce, 0x5c, 0x00),
            Self::Stash => Color32::from_rgb(0xa8, 0x88, 0x00),
            Self::Other => Color32::from_rgb(0x55, 0x57, 0x53),
        }
    }
}

/// What is checked out comes first, then the branches, and the rest in the order of the names.
pub(crate) fn labels(snapshot: &RefSnapshot) -> Labels {
    let mut labels = Labels::new();
    let mut add = |commit: CommitId, label: Label| labels.entry(commit).or_default().push(label);
    if let Head::Detached(commit) = snapshot.head {
        let label = Label {
            key: RowKey::DetachedHead,
            kind: Kind::Branch,
            text: String::new(),
            is_head: true,
        };
        add(commit, label);
    }
    for reference in &snapshot.refs {
        let branch = reference.name.branch();
        let label = Label {
            key: RowKey::Ref(reference.name.clone()),
            kind: match reference.name.kind() {
                RefKind::Branch => Kind::Branch,
                RefKind::RemoteBranch => Kind::Remote,
                RefKind::Tag => Kind::Tag,
                RefKind::Stash => Kind::Stash,
                RefKind::Other => Kind::Other,
            },
            text: reference.name.short().to_string(),
            is_head: branch.is_some() && branch.as_ref() == snapshot.head.branch(),
        };
        add(reference.commit, label);
    }
    for stash in &snapshot.stashes {
        let label = Label {
            key: RowKey::Stash(stash.index),
            kind: Kind::Stash,
            text: format!("stash@{{{}}}", stash.index),
            is_head: false,
        };
        add(stash.commit, label);
    }
    for labels in labels.values_mut() {
        labels.sort_by_key(|label| (!label.is_head, label.kind as u8));
    }
    labels
}

impl Label {
    /// The text, in which the word for what is checked out stands out.
    fn job(&self) -> LayoutJob {
        let font = FontId::proportional(SMALL_TEXT_SIZE);
        let format = |colour| TextFormat::simple(font.clone(), colour);
        let mut job = LayoutJob::default();
        if self.is_head {
            job.append("HEAD", 0.0, format(HEAD_TEXT));
        }
        if self.is_head && !self.text.is_empty() {
            job.append(" -> ", 0.0, format(TEXT));
        }
        job.append(&self.text, 0.0, format(TEXT));
        job
    }

    fn name(&self) -> &str {
        if self.text.is_empty() {
            "HEAD"
        } else {
            &self.text
        }
    }

    /// Draw the label at the left of `rect`, and return its response.
    pub(crate) fn show(&self, ui: &Ui, rect: Rect, id: Id, theme: &Theme) -> Response {
        let galley = ui.painter().layout_job(self.job());
        let size = galley.size() + vec2(12.0, 4.0);
        let badge = Align2::LEFT_CENTER.anchor_size(rect.left_center(), size);
        let stroke = Stroke::new(1.0, theme.surface.pane);
        let painter = ui.painter_at(rect);
        painter.rect(badge, 6.0, self.kind.colour(), stroke, StrokeKind::Outside);
        painter.galley(badge.min + vec2(6.0, 2.0), galley, TEXT);
        let id = id.with(&self.key);
        let response = ui.interact(badge.intersect(rect), id, Sense::click());
        describe(&response, self.name());
        response
    }
}

/// Draw labels side by side. Returns where they end, and the response of each.
pub(crate) fn show_labels<'label>(
    ui: &Ui,
    rect: Rect,
    id: Id,
    labels: &'label [Label],
    theme: &Theme,
) -> (f32, Vec<(&'label Label, Response)>) {
    let mut left = rect.left();
    let mut responses = Vec::new();
    for label in labels {
        if left >= rect.right() {
            break;
        }
        let response = label.show(ui, rect.with_min_x(left), id, theme);
        left = response.rect.right() + GAP;
        responses.push((label, response));
    }
    (left, responses)
}

#[cfg(test)]
mod tests;
