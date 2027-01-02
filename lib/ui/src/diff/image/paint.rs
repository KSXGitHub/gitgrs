use super::{
    Difference, ImageDiff, Mode, Pane, Version, Versions,
    layout::{CAPTION, GAP, column_width},
};
use crate::{
    picture::{ShownPicture, on_pixel},
    theme::{SMALL_TEXT_SIZE, TEXT_SIZE, Theme},
};
use egui::{
    Align2, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

/// How many lines there are to say why there is no picture.
const MOST_LINES: usize = 4;

fn caption(role: &str, version: &Version) -> String {
    match version {
        Version::Shown(shown) => {
            let (width, height) = shown.size();
            format!("{role} ({width} x {height})")
        }
        Version::Released(width, height) => format!("{role} ({width} x {height})"),
        Version::Failed(_) => role.to_owned(),
    }
}

/// One of two versions that are beside each other.
struct Part<'version> {
    version: &'version mut Version,
    size: Vec2,
    role: &'static str,
}

impl Part<'_> {
    /// Draw the version in the middle of a column, and the caption under it.
    fn paint(self, painter: &Painter, column: Rect, theme: &Theme) {
        let corner = on_pixel(painter, column.center() - self.size / 2.0);
        let place = Rect::from_min_size(corner, self.size);
        self.version.paint(painter, place, theme);
        painter.text(
            column.center_bottom() + vec2(0.0, CAPTION / 2.0),
            Align2::CENTER_CENTER,
            caption(self.role, self.version),
            FontId::proportional(SMALL_TEXT_SIZE),
            theme.ink.dim,
        );
    }
}

impl Versions {
    /// The versions that there are, with the sizes that they are drawn with.
    fn parts(&mut self, old_size: Option<Vec2>, new_size: Option<Vec2>) -> Vec<Part<'_>> {
        let roles = if self.old.is_some() && self.new.is_some() {
            ("before", "after")
        } else {
            ("removed", "added")
        };
        let old = self.old.as_mut().zip(old_size);
        let old = old.map(|(version, size)| Part {
            version,
            size,
            role: roles.0,
        });
        let new = self.new.as_mut().zip(new_size);
        let new = new.map(|(version, size)| Part {
            version,
            size,
            role: roles.1,
        });
        old.into_iter().chain(new).collect()
    }
}

/// Write a sentence in the middle of `rect`, in as many lines as there is room for.
fn paint_sentence(painter: &Painter, rect: Rect, text: String, theme: &Theme) {
    let ink = theme.ink.dim;
    let font = FontId::proportional(TEXT_SIZE);
    let mut job = LayoutJob::simple(text, font, ink, rect.width());
    job.wrap = TextWrapping {
        max_rows: MOST_LINES,
        ..TextWrapping::wrap_at_width(rect.width())
    };
    job.halign = egui::Align::Center;
    let galley = painter.layout_job(job);
    let top = rect.center().y - galley.size().y / 2.0;
    painter.galley(Pos2::new(rect.center().x, top), galley, ink);
}

fn outline(painter: &Painter, rect: Rect, theme: &Theme) {
    let stroke = Stroke::new(1.0, theme.surface.border);
    painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Outside);
}

impl Version {
    /// Draw the picture in `rect`, or say why it is not there.
    fn paint(&mut self, painter: &Painter, rect: Rect, theme: &Theme) {
        match self {
            Self::Shown(shown) => {
                outline(painter, rect, theme);
                shown.paint(painter, rect, 1.0);
            }
            Self::Released(..) => outline(painter, rect, theme),
            Self::Failed(reason) => paint_sentence(painter, rect, reason.clone(), theme),
        }
    }

    fn picture(&mut self) -> Option<&mut ShownPicture> {
        match self {
            Self::Shown(shown) => Some(shown),
            Self::Released(..) | Self::Failed(_) => None,
        }
    }
}

impl ImageDiff {
    pub(super) fn paint(&mut self, ui: &Ui, rect: Rect, theme: &Theme) {
        let pane = Pane {
            width: rect.width(),
            pixels_per_point: ui.pixels_per_point(),
        };
        let painter = ui.painter_at(rect);
        match self.mode() {
            Mode::SideBySide => self.paint_beside(&painter, rect, pane, theme),
            Mode::Difference => self.paint_difference(&painter, rect, pane, theme),
            Mode::Slider | Mode::Overlay => self.paint_together(&painter, rect, pane, theme),
        }
    }

    fn paint_beside(&mut self, painter: &Painter, rect: Rect, pane: Pane, theme: &Theme) {
        let (old_size, new_size) = self.extents().side_by_side(pane);
        let Some(versions) = &mut self.versions else {
            return;
        };
        let parts = versions.parts(old_size, new_size);
        let highest = parts.iter().map(|part| part.size.y).fold(0.0, f32::max);
        let columns = parts.iter().map(|part| column_width(part.size) + GAP);
        let width: f32 = columns.sum();
        let row = Rect::from_min_size(
            rect.center_top() - vec2((width - GAP) / 2.0, 0.0),
            vec2(width, highest),
        );
        let mut left = row.left();
        for part in parts {
            let column = row
                .with_min_x(left)
                .with_max_x(left + column_width(part.size));
            left = column.right() + GAP;
            part.paint(painter, column, theme);
        }
    }

    /// Where both pictures are when they are on top of each other.
    fn composite(&self, painter: &Painter, rect: Rect, pane: Pane) -> [Rect; 3] {
        let composite = self.extents().composite(pane);
        let corner = rect.center_top() - vec2(composite.whole.x / 2.0, 0.0);
        let corner = on_pixel(painter, corner);
        [composite.whole, composite.old, composite.new]
            .map(|size| Rect::from_min_size(corner, size))
    }

    fn paint_together(&mut self, painter: &Painter, rect: Rect, pane: Pane, theme: &Theme) {
        let [whole, old_rect, new_rect] = self.composite(painter, rect, pane);
        outline(painter, whole, theme);
        let (mode, share) = (self.mode(), self.share);
        let Some(versions) = &mut self.versions else {
            return;
        };
        let old = versions.old.as_mut().and_then(Version::picture);
        let new = versions.new.as_mut().and_then(Version::picture);
        let (Some(old), Some(new)) = (old, new) else {
            return;
        };
        if mode == Mode::Overlay {
            old.paint(painter, old_rect, 1.0 - share);
            new.paint(painter, new_rect, share);
            return;
        }
        let divider = whole.left() + whole.width() * share;
        let clip = painter.clip_rect();
        let left = painter.with_clip_rect(clip.with_max_x(divider));
        old.paint(&left, old_rect, 1.0);
        let right = painter.with_clip_rect(clip.with_min_x(divider));
        new.paint(&right, new_rect, 1.0);
        let stroke = Stroke::new(1.0, theme.ink.link);
        painter.vline(divider, whole.y_range(), stroke);
    }

    fn paint_difference(&mut self, painter: &Painter, rect: Rect, pane: Pane, theme: &Theme) {
        let [whole, ..] = self.composite(painter, rect, pane);
        outline(painter, whole, theme);
        match &mut self.difference {
            Difference::Shown(shown) => shown.paint(painter, whole, 1.0),
            Difference::Failed(reason) => paint_sentence(painter, whole, reason.clone(), theme),
            Difference::Unread | Difference::Reading(_) => {
                paint_sentence(painter, whole, "Loading…".to_owned(), theme)
            }
        }
    }
}

#[cfg(test)]
mod tests;
