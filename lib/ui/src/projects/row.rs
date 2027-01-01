use super::details::Known;
use crate::{
    date,
    icon::Icon,
    list::Entry,
    theme::{SMALL_TEXT_SIZE, TEXT_SIZE, Theme},
    widget::{elide_middle, elided, line},
};
use egui::{Align2, Color32, FontId, Painter, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use gitgrs_doap::Project;
use gitgrs_git::Timestamp;

pub(super) const HEIGHT: u32 = 64;
const PADDING: f32 = 14.0;
const NAME_SIZE: f32 = 16.0;
const TIME_WIDTH: f32 = 130.0;
/// How much room a description needs to say anything.
const LEAST_DESCRIPTION: f32 = 40.0;
/// How wide the name of a language can be.
const CHIP_WIDTH: f32 = 100.0;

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
        self.paint_name(&painter, name, ink, dim);
        if let Some(opened) = self.opened {
            let text = date::describe(opened, now);
            let font = FontId::proportional(SMALL_TEXT_SIZE);
            painter.text(time.right_center(), Align2::RIGHT_CENTER, text, font, dim);
        }
        self.paint_place(&painter, bottom, dim, theme);
    }

    /// Write the name, and the description if there is room.
    fn paint_name(&self, painter: &Painter, rect: Rect, ink: Color32, dim: Color32) {
        let project = self.project();
        let name = project.and_then(|project| project.name.as_deref());
        let font = FontId::proportional(NAME_SIZE);
        let end = line(painter, rect, name.unwrap_or(&self.name), font, ink);
        let rest = rect.with_min_x(end + 12.0).with_max_x(rect.right() - 12.0);
        let description = project.and_then(|project| project.description.as_deref());
        if let Some(text) = description.filter(|_| rest.width() > LEAST_DESCRIPTION) {
            line(painter, rest, text, FontId::proportional(TEXT_SIZE), dim);
        }
    }

    /// What the project says about itself.
    fn project(&self) -> Option<&Project> {
        match self.known {
            Known::Read(read) => Some(&read.project),
            Known::Nothing | Known::Missing(_) => None,
        }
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
            Known::Read(read) => {
                let branch = read.branch.as_deref().unwrap_or_default();
                (branch, theme.ink.on_selected)
            }
            Known::Missing(_) => ("Cannot be opened", theme.ink.warning),
        };
        let mut left = rect.left();
        if !text.is_empty() {
            let (label, _) = rect.split_left_right_at_fraction(0.4);
            left = line(painter, label, text, font.clone(), colour) + 10.0;
        }
        let languages = self.project().map(|project| project.languages.as_slice());
        let end = paint_chips(painter, rect, languages.unwrap_or_default(), theme);
        let path = elide_middle(painter, &self.path, &font, end - left);
        let position = pos2(left, rect.center().y);
        painter.text(position, Align2::LEFT_CENTER, path, font, dim);
    }
}

/// Draw a chip for each language at the right, as long as they leave half of the room. Returns
/// where the first one starts.
fn paint_chips(painter: &Painter, rect: Rect, languages: &[String], theme: &Theme) -> f32 {
    let mut right = rect.right();
    for language in languages.iter().rev() {
        let font = FontId::proportional(SMALL_TEXT_SIZE);
        let text = elided(painter, language, font, theme.ink.text, CHIP_WIDTH);
        let size = text.size() + vec2(10.0, 4.0);
        if right - size.x < rect.center().x {
            break;
        }
        let corner = pos2(right - size.x, rect.center().y - size.y / 2.0);
        let chip = Rect::from_min_size(corner, size);
        painter.rect_filled(chip, 4.0, theme.surface.border);
        painter.galley(corner + vec2(5.0, 2.0), text, theme.ink.text);
        right = chip.left() - 6.0;
    }
    right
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
