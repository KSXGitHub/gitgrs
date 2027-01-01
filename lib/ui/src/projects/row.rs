use super::details::Known;
use crate::{
    date,
    icon::Icon,
    list::Entry,
    theme::{SMALL_TEXT_SIZE, Theme},
    widget::{elide_middle, line},
};
use egui::{Align2, Color32, FontId, Painter, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use gitgrs_git::Timestamp;

pub(super) const HEIGHT: u32 = 64;
const PADDING: f32 = 14.0;
const NAME_SIZE: f32 = 16.0;
const TIME_WIDTH: f32 = 130.0;

/// What a row of the list of projects shows.
pub(super) struct Row<'row> {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) known: Known<'row>,
    /// When the repository was last opened, or nothing if it never was.
    pub(super) opened: Option<Timestamp>,
    /// Whether the row is checked, while rows can be.
    pub(super) is_checked: Option<bool>,
}

impl Row<'_> {
    pub(super) fn paint(&self, ui: &Ui, entry: &Entry, now: i64, theme: &Theme) {
        let painter = ui.painter_at(entry.rect.intersect(ui.clip_rect()));
        self.paint_background(&painter, entry, theme);
        let (left, rest) = entry
            .rect
            .shrink2(vec2(PADDING, 8.0))
            .split_left_right_at_x(entry.rect.left() + PADDING + 32.0);
        let sign = Rect::from_center_size(left.left_center() + vec2(10.0, 0.0), vec2(20.0, 20.0));
        let (ink, dim) = if self.is_missing() {
            let pale = theme.ink.dim.gamma_multiply(0.75);
            (pale, pale)
        } else {
            (theme.ink.text, theme.ink.dim)
        };
        match self.is_checked {
            Some(is_checked) => paint_check(&painter, sign, is_checked, theme),
            None => Icon::Folder.paint(&painter, sign, dim),
        }
        let (top, bottom) = rest.split_top_bottom_at_fraction(0.52);
        let (name, time) = top.split_left_right_at_x(top.right() - TIME_WIDTH);
        line(
            &painter,
            name,
            &self.name,
            FontId::proportional(NAME_SIZE),
            ink,
        );
        if let Some(opened) = self.opened {
            let text = date::describe(opened, now);
            let font = FontId::proportional(SMALL_TEXT_SIZE);
            painter.text(time.right_center(), Align2::RIGHT_CENTER, text, font, dim);
        }
        self.paint_place(&painter, bottom, dim, theme);
    }

    fn is_missing(&self) -> bool {
        matches!(self.known, Known::Missing(_))
    }

    fn paint_background(&self, painter: &Painter, entry: &Entry, theme: &Theme) {
        let fill = if entry.is_selected {
            theme.surface.selected
        } else if entry.response.hovered() {
            theme.surface.hovered
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(entry.rect, 0.0, fill);
        if entry.index > 0 {
            let stroke = Stroke::new(1.0, theme.surface.border);
            painter.hline(entry.rect.x_range(), entry.rect.top(), stroke);
        }
    }

    /// Write the branch and the path. The end of a path says the most, so that what does not
    /// fit is cut out of its middle.
    fn paint_place(&self, painter: &Painter, rect: Rect, dim: Color32, theme: &Theme) {
        let font = FontId::proportional(SMALL_TEXT_SIZE);
        let (text, colour) = match self.known {
            Known::Nothing => ("", dim),
            Known::Branch(branch) => (branch, theme.ink.on_selected),
            Known::Missing(_) => ("Cannot be opened", theme.ink.warning),
        };
        let mut left = rect.left();
        if !text.is_empty() {
            let (label, _) = rect.split_left_right_at_fraction(0.4);
            left = line(painter, label, text, font.clone(), colour) + 10.0;
        }
        let path = elide_middle(painter, &self.path, &font, rect.right() - left);
        let position = pos2(left, rect.center().y);
        painter.text(position, Align2::LEFT_CENTER, path, font, dim);
    }
}

fn paint_check(painter: &Painter, rect: Rect, is_checked: bool, theme: &Theme) {
    let (fill, border) = if is_checked {
        (theme.surface.accent, theme.surface.accent)
    } else {
        (theme.surface.content, theme.ink.dim)
    };
    let stroke = Stroke::new(1.0, border);
    painter.rect(rect, 4.0, fill, stroke, StrokeKind::Inside);
    if is_checked {
        Icon::Check.paint(painter, rect.shrink(3.0), theme.ink.on_accent);
    }
}
