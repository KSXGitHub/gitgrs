use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, epaint::CubicBezierShape, pos2, vec2};
use gitgrs_history::GraphRow;
use gitgrs_lanes::{COLOURS, Edge, LaneIndex};

/// The width of a lane.
pub(crate) const LANE_WIDTH: f32 = 16.0;
const DOT_RADIUS: f32 = 5.0;
const LINE_WIDTH: f32 = 2.0;

const PALETTE: [Color32; COLOURS as usize] = [
    Color32::from_rgb(196, 160, 0),
    Color32::from_rgb(78, 154, 6),
    Color32::from_rgb(206, 92, 0),
    Color32::from_rgb(32, 74, 135),
    Color32::from_rgb(108, 53, 102),
    Color32::from_rgb(164, 0, 0),
    Color32::from_rgb(138, 226, 52),
    Color32::from_rgb(252, 175, 62),
    Color32::from_rgb(114, 159, 207),
    Color32::from_rgb(252, 233, 79),
    Color32::from_rgb(136, 138, 133),
    Color32::from_rgb(173, 127, 168),
    Color32::from_rgb(233, 185, 110),
    Color32::from_rgb(239, 41, 41),
];

fn colour(index: u8) -> Color32 {
    let colour = PALETTE.get(usize::from(index)).copied();
    colour.unwrap_or(Color32::GRAY)
}

/// The place of the middle of a lane in a row.
fn middle(row: Rect, lane: LaneIndex) -> Pos2 {
    let left = LANE_WIDTH * lane.0 as f32;
    pos2(row.left() + left + LANE_WIDTH / 2.0, row.center().y)
}

/// How many lanes are in use in a row, given the row above it.
pub(crate) fn lanes_in_use(above: Option<&GraphRow>, graph: &GraphRow) -> usize {
    let from = graph.row.edges.iter().map(|edge| edge.from);
    let above = above.into_iter().flat_map(|above| &above.row.edges);
    let lanes = from.chain(above.map(|edge| edge.to));
    let last = lanes.fold(graph.row.dot, LaneIndex::max);
    last.0.saturating_add(1)
}

/// How many lanes are drawn in `width` if there are more than fit. They leave room for the mark
/// of a commit beside them.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cast of a float saturates, and a width is not negative"
)]
pub(crate) fn lanes_within(width: f32) -> usize {
    let lanes = (width / LANE_WIDTH) as usize;
    lanes.saturating_sub(1)
}

/// Draw the place where the lanes of a row are cut off. A commit whose lane is beyond it is an
/// arrow that points there.
pub(crate) fn paint_end(
    painter: &Painter,
    row: Rect,
    graph: &GraphRow,
    lanes: usize,
    ink: Color32,
) {
    let edge = row.left() + LANE_WIDTH * lanes as f32;
    painter.vline(edge, row.y_range(), Stroke::new(1.0, ink));
    if graph.row.dot.0 >= lanes {
        let center = middle(row, LaneIndex(lanes));
        let corners = [vec2(-4.0, -6.0), vec2(6.0, 0.0), vec2(-4.0, 6.0)];
        let corners = corners.map(|corner| center + corner).to_vec();
        let fill = colour(graph.row.colour);
        painter.add(Shape::convex_polygon(corners, fill, Stroke::NONE));
    }
}

/// Draw the lines from a row to the next one.
pub(crate) fn paint_lines(painter: &Painter, row: Rect, graph: &GraphRow) {
    let below = row.translate(vec2(0.0, row.height()));
    for edge in &graph.row.edges {
        paint_edge(
            painter,
            *edge,
            middle(row, edge.from),
            middle(below, edge.to),
        );
    }
}

fn paint_edge(painter: &Painter, edge: Edge, start: Pos2, end: Pos2) {
    let stroke = Stroke::new(LINE_WIDTH, colour(edge.colour));
    if edge.from == edge.to {
        painter.line_segment([start, end], stroke);
        return;
    }
    let halfway = (start.y + end.y) / 2.0;
    let points = [start, pos2(start.x, halfway), pos2(end.x, halfway), end];
    let curve = CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke);
    painter.add(curve);
}

/// Draw the commit of a row, and an arrow where a line ends before its commit or starts again.
pub(crate) fn paint_dot(painter: &Painter, row: Rect, graph: &GraphRow) {
    let dot = middle(row, graph.row.dot);
    let fill = colour(graph.row.colour);
    if graph.is_resumed {
        paint_arrow(painter, dot, -row.height() / 2.0, fill);
    }
    painter.circle_filled(dot, DOT_RADIUS, fill);
    for lane in &graph.row.parked {
        let start = middle(row, *lane);
        paint_arrow(painter, start, row.height() / 2.0 - 3.0, Color32::GRAY);
    }
}

/// An arrow up or down by `length`.
fn paint_arrow(painter: &Painter, start: Pos2, length: f32, colour: Color32) {
    let stroke = Stroke::new(LINE_WIDTH, colour);
    let tip = start + vec2(0.0, length);
    painter.line_segment([start, tip], stroke);
    for side in [-1.0, 1.0] {
        let back = vec2(side * 3.5, -3.5 * length.signum());
        painter.line_segment([tip, tip + back], stroke);
    }
}

#[cfg(test)]
mod tests;
