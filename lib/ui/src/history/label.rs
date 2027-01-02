use super::sidebar::RowKey;
use crate::{
    theme::{SMALL_TEXT_SIZE, Theme},
    widget::{describe, elide_middle},
};
use egui::{
    Align2, Color32, FontId, Galley, Id, Painter, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use gitgrs_git::{CommitId, Head, RefKind, RefSnapshot};
use gitgrs_text::spell_controls;
use std::{collections::HashMap, sync::Arc};

const TEXT: Color32 = Color32::from_rgb(238, 238, 236);
const HEAD_TEXT: Color32 = Color32::from_rgb(52, 226, 226);
/// What is between two labels.
const GAP: f32 = 4.0;
/// What is around the text of a label.
const PADDING: Vec2 = vec2(6.0, 2.0);
/// A name that needs more than this is cut in the middle.
const MOST_WIDTH: f32 = 240.0;
/// So many names beyond those in the row are listed.
const MOST_NAMES: usize = 20;
/// The part of a row that the labels may take, so that the subject is seen as well.
const MOST_OF_ROW: f32 = 0.6;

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
            text: spell_controls(&reference.name.short().to_string()).into_owned(),
            is_head: branch.is_some() && branch.as_ref() == snapshot.head.branch(),
        };
        add(reference.commit, label);
    }
    for stash in &snapshot.stashes {
        let label = Label {
            key: RowKey::Stash(stash.commit),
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

/// Draw the background of a label around its text. Returns where it is.
fn paint_badge(
    painter: &Painter,
    rect: Rect,
    text: Arc<Galley>,
    fill: Color32,
    theme: &Theme,
) -> Rect {
    let size = text.size() + 2.0 * PADDING;
    let badge = Align2::LEFT_CENTER.anchor_size(rect.left_center(), size);
    let stroke = Stroke::new(1.0, theme.surface.pane);
    painter.rect(badge, 6.0, fill, stroke, StrokeKind::Outside);
    painter.galley(badge.min + PADDING, text, TEXT);
    badge
}

impl Label {
    /// The text, in which the word for what is checked out stands out. `text` is as much of the
    /// name as there is room for.
    fn job(&self, text: &str) -> LayoutJob {
        let font = FontId::proportional(SMALL_TEXT_SIZE);
        let format = |colour| TextFormat::simple(font.clone(), colour);
        let mut job = LayoutJob::default();
        if self.is_head {
            job.append("HEAD", 0.0, format(HEAD_TEXT));
        }
        if self.is_head && !self.text.is_empty() {
            job.append(" -> ", 0.0, format(TEXT));
        }
        job.append(text, 0.0, format(TEXT));
        job
    }

    fn name(&self) -> &str {
        if self.text.is_empty() {
            "HEAD"
        } else {
            &self.text
        }
    }

    /// The text in at most `width`, and whether it is the whole name.
    fn lay_out(&self, painter: &Painter, width: f32) -> (Arc<Galley>, bool) {
        let whole = painter.layout_job(self.job(&self.text));
        let excess = whole.size().x - width;
        if excess <= 0.0 {
            return (whole, true);
        }
        let font = FontId::proportional(SMALL_TEXT_SIZE);
        let name = painter.layout_no_wrap(self.text.clone(), font.clone(), TEXT);
        let text = elide_middle(painter, &self.text, &font, name.size().x - excess);
        (painter.layout_job(self.job(&text)), false)
    }
}

/// Draw labels side by side, and how many there are beyond those that fit. Returns where they
/// end, and the response of each.
pub(crate) fn show_labels<'label>(
    ui: &Ui,
    rect: Rect,
    id: Id,
    labels: &'label [Label],
    theme: &Theme,
) -> (f32, Vec<(&'label Label, Response)>) {
    let painter = ui.painter_at(rect);
    let end = rect.left() + rect.width() * MOST_OF_ROW;
    let most = MOST_WIDTH.min(end - rect.left()) - 2.0 * PADDING.x;
    let mut left = rect.left();
    let mut responses = Vec::new();
    for (index, label) in labels.iter().enumerate() {
        let rest = rect.with_min_x(left);
        let (text, is_whole) = label.lay_out(&painter, most);
        if index > 0 && left + text.size().x + 2.0 * PADDING.x > end {
            let hidden = labels.get(index..).unwrap_or_default();
            left = show_count(ui, rest, id.with("hidden"), hidden, theme);
            break;
        }
        let badge = paint_badge(&painter, rest, text, label.kind.colour(), theme);
        let area = badge.intersect(rect);
        let mut response = ui.interact(area, id.with(&label.key), Sense::CLICK);
        describe(&response, label.name());
        if !is_whole {
            response = response.on_hover_text(label.name());
        }
        left = badge.right() + GAP;
        responses.push((label, response));
    }
    (left, responses)
}

/// Draw how many labels there is no room for. Returns where that ends.
fn show_count(ui: &Ui, rect: Rect, id: Id, hidden: &[Label], theme: &Theme) -> f32 {
    let painter = ui.painter_at(rect);
    let text = format!("+{}", hidden.len());
    let font = FontId::proportional(SMALL_TEXT_SIZE);
    let galley = painter.layout_no_wrap(text.clone(), font, TEXT);
    let badge = paint_badge(&painter, rect, galley, Kind::Other.colour(), theme);
    let response = ui.interact(badge.intersect(rect), id, Sense::hover());
    describe(&response, &text);
    response.on_hover_ui(|ui| {
        let (named, others) = hidden.split_at_checked(MOST_NAMES).unwrap_or((hidden, &[]));
        for label in named {
            ui.label(label.name());
        }
        if !others.is_empty() {
            ui.weak(format!("and {} more", others.len()));
        }
    });
    badge.right() + GAP
}

#[cfg(test)]
mod tests;
