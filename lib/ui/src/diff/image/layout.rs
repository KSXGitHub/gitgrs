use super::{Mode, Pane};
use crate::picture::{fit, natural_size};
use egui::{Vec2, vec2};

/// The height of the row of buttons, in points.
pub(super) const CONTROLS: f32 = 48.0;
/// The height of the row with the slider.
pub(super) const SLIDER: f32 = 32.0;
pub(super) const MARGIN: f32 = 12.0;
/// What is between two pictures.
pub(super) const GAP: f32 = 16.0;
/// The height of the line under a picture.
pub(super) const CAPTION: f32 = 26.0;
/// How much room there is to say why there is no picture.
const FAILURE: Vec2 = vec2(360.0, 72.0);

/// How much room a caption has at least.
const CAPTION_WIDTH: f32 = 150.0;

/// How wide a picture is along with its caption.
pub(super) fn column_width(size: Vec2) -> f32 {
    size.x.max(CAPTION_WIDTH)
}

/// What is in the place of one version.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Side {
    /// A picture, and how many pixels wide and high it is.
    Picture(u32, u32),
    /// A few words.
    Failure,
}

/// How large both versions are.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Extents {
    pub(super) old: Option<Side>,
    pub(super) new: Option<Side>,
}

impl Mode {
    pub(super) fn has_slider(self) -> bool {
        matches!(self, Self::Slider | Self::Overlay)
    }
}

impl Side {
    fn size(self, pixels_per_point: f32) -> Vec2 {
        match self {
            Self::Picture(width, height) => natural_size(width, height, pixels_per_point),
            Self::Failure => FAILURE,
        }
    }
}

impl Extents {
    /// Whether there are two pictures.
    pub(super) fn can_compare(self) -> bool {
        let sides = (self.old, self.new);
        matches!(sides, (Some(Side::Picture(..)), Some(Side::Picture(..))))
    }

    /// The size that each version is drawn with. Both are made smaller by the same factor if
    /// they and their captions do not fit beside each other.
    pub(super) fn side_by_side(self, pane: Pane) -> (Option<Vec2>, Option<Vec2>) {
        let size = |side: Option<Side>| side.map(|side| side.size(pane.pixels_per_point));
        let (old, new) = (size(self.old), size(self.new));
        let gap = if old.is_some() && new.is_some() {
            GAP
        } else {
            0.0
        };
        let sizes = || [old, new].into_iter().flatten();
        let widths: f32 = sizes().map(|size| size.x).sum();
        let room = (pane.width - 2.0 * MARGIN - gap).max(1.0);
        let scale = (room / widths.max(1.0)).min(1.0);
        // A caption can be wider than its picture, and takes the room from the other one.
        let is_small = |size: &Vec2| size.x * scale < CAPTION_WIDTH;
        let taken: f32 = sizes().filter(is_small).map(|_| CAPTION_WIDTH).sum();
        let others: f32 = sizes()
            .filter(|size| !is_small(size))
            .map(|size| size.x)
            .sum();
        let scale = ((room - taken).max(1.0) / others.max(1.0)).min(scale);
        (old.map(|size| size * scale), new.map(|size| size * scale))
    }

    /// The sizes of both versions on top of each other. They are made smaller by the same factor if
    /// the larger one does not fit.
    pub(super) fn composite(self, pane: Pane) -> Composite {
        let size = |side: Option<Side>| {
            let size = side.map(|side| side.size(pane.pixels_per_point));
            size.unwrap_or_default()
        };
        let (old, new) = (size(self.old), size(self.new));
        let natural = old.max(new);
        let whole = fit(natural, pane.width - 2.0 * MARGIN);
        let scale = whole.x / natural.x.max(1.0);
        Composite {
            whole,
            old: old * scale,
            new: new * scale,
        }
    }

    pub(super) fn height(self, mode: Mode, pane: Pane) -> u64 {
        let content = match mode {
            Mode::SideBySide => {
                let (old, new) = self.side_by_side(pane);
                let highest = old.unwrap_or_default().y.max(new.unwrap_or_default().y);
                highest + CAPTION
            }
            Mode::Slider | Mode::Overlay | Mode::Difference => self.composite(pane).whole.y,
        };
        let slider = if mode.has_slider() { SLIDER } else { 0.0 };
        let height = CONTROLS + slider + content + MARGIN;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a cast of a float saturates"
        )]
        let height = height.ceil() as u64;
        height
    }
}

/// Two pictures on top of each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Composite {
    pub(super) whole: Vec2,
    pub(super) old: Vec2,
    pub(super) new: Vec2,
}

#[cfg(test)]
mod tests;
