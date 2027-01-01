use egui::{
    Color32, Rect, Shape,
    epaint::{ClippedShape, ColorMode},
};

/// A line on the screen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    pub(crate) colour: Color32,
    pub(crate) rect: Rect,
}

/// The lines with more than two points in a shape, such as a wave.
pub(crate) fn lines(shape: &ClippedShape) -> Option<Line> {
    let Shape::Path(path) = &shape.shape else {
        return None;
    };
    let ColorMode::Solid(colour) = path.stroke.color else {
        return None;
    };
    let rect = Rect::from_points(&path.points).intersect(shape.clip_rect);
    (!path.closed && rect.is_positive()).then_some(Line { colour, rect })
}
