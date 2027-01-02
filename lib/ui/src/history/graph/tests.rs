use super::{LANE_WIDTH, lanes_in_use, lanes_within, paint_dot, paint_end, paint_lines};
use egui::{Color32, Context, Painter, Pos2, RawInput, Rect, Shape, epaint::ColorMode, pos2, vec2};
use gitgrs_history::GraphRow;
use gitgrs_lanes::{Edge, LaneIndex, Row};
use pretty_assertions::assert_eq;

const ROW: Rect = Rect {
    min: pos2(100.0, 40.0),
    max: pos2(200.0, 64.0),
};

fn edge(from: usize, to: usize, colour: u8) -> Edge {
    Edge {
        from: LaneIndex(from),
        to: LaneIndex(to),
        colour,
    }
}

/// A commit in the second lane, whose line goes on to the left of it beside another one.
fn graph() -> GraphRow {
    GraphRow {
        row: Row {
            dot: LaneIndex(1),
            colour: 1,
            is_tip: false,
            edges: vec![edge(0, 0, 0), edge(1, 0, 1)],
            parked: Vec::new(),
        },
        is_resumed: false,
    }
}

fn shapes(paint: impl Fn(&Painter)) -> Vec<Shape> {
    let mut output = Context::default().run_ui(RawInput::default(), |ui| {
        paint(&ui.painter().with_clip_rect(Rect::EVERYTHING));
    });
    output.textures_delta.clear();
    output.shapes.into_iter().map(|shape| shape.shape).collect()
}

/// Where the lines without a bend begin and end.
fn segments(shapes: &[Shape]) -> Vec<[Pos2; 2]> {
    let segments = shapes.iter().filter_map(|shape| match shape {
        Shape::LineSegment { points, .. } => Some(*points),
        _ => None,
    });
    segments.collect()
}

fn dot(shapes: &[Shape]) -> (Pos2, Color32) {
    let mut circles = shapes.iter().filter_map(|shape| match shape {
        Shape::Circle(circle) => Some((circle.center, circle.fill)),
        _ => None,
    });
    circles.next().expect("there is a dot")
}

#[test]
fn a_line_leads_from_the_middle_of_a_lane_to_that_of_the_next_row() {
    let below = vec2(0.0, ROW.height());
    let (commit, colour) = dot(&shapes(|painter| paint_dot(painter, ROW, &graph())));
    let first_lane = commit - vec2(LANE_WIDTH, 0.0);
    assert!(ROW.left() < first_lane.x && first_lane.x < ROW.left() + LANE_WIDTH);
    assert_eq!(commit.y, ROW.center().y);
    let lines = shapes(|painter| paint_lines(painter, ROW, &graph()));
    assert_eq!(segments(&lines), [[first_lane, first_lane + below]]);
    let curve = lines.iter().find_map(|shape| match shape {
        Shape::CubicBezier(curve) => Some(curve),
        _ => None,
    });
    let curve = curve.expect("the line to the other lane is bent");
    let [start, first, second, end] = curve.points;
    assert_eq!((start, end), (commit, first_lane + below));
    // It leaves one lane and enters the other straight down.
    assert_eq!((first.x, second.x), (start.x, end.x));
    assert_eq!([first.y, second.y], [(start.y + end.y) / 2.0; 2]);
    assert_eq!(curve.stroke.color, ColorMode::Solid(colour));
}

#[test]
fn an_arrow_points_to_where_a_line_goes_on() {
    let cut = GraphRow {
        row: Row {
            parked: vec![LaneIndex(0)],
            ..graph().row
        },
        is_resumed: true,
    };
    let shapes = shapes(|painter| paint_dot(painter, ROW, &cut));
    let (commit, _) = dot(&shapes);
    let lane = commit - vec2(LANE_WIDTH, 0.0);
    let segments = segments(&shapes);
    let (arrows, _) = segments.as_chunks::<3>();
    assert_eq!(arrows.len(), 2);
    check_arrow(arrows[0], commit, -1.0);
    check_arrow(arrows[1], lane, 1.0);
}

/// An arrow is a line to its tip, and two short ones from there to the sides.
fn check_arrow([[start, tip], [_, left], [_, right]]: [[Pos2; 2]; 3], from: Pos2, down: f32) {
    assert_eq!((start, tip.x), (from, from.x));
    let length = (tip.y - start.y) * down;
    assert!((6.0..=ROW.height() / 2.0).contains(&length), "{length}");
    assert!(left.x < tip.x && tip.x < right.x);
    // The head is open towards the start.
    for end in [left, right] {
        assert!((end.y - start.y).abs() < length, "{end} {start}");
        assert!((end.x - tip.x).abs() < LANE_WIDTH / 2.0);
    }
}

#[test]
fn the_subject_begins_after_the_last_lane() {
    let first_lane = |edges| GraphRow {
        row: Row {
            dot: LaneIndex(0),
            edges,
            ..graph().row
        },
        is_resumed: false,
    };
    let (dot_alone, coming) = (first_lane(Vec::new()), first_lane(vec![edge(0, 3, 0)]));
    assert_eq!(lanes_in_use(None, &dot_alone), 1);
    assert_eq!(lanes_in_use(None, &graph()), 2);
    assert_eq!(lanes_in_use(Some(&coming), &graph()), 4);
}

#[test]
fn a_commit_beyond_the_last_lane_is_an_arrow_beside_it() {
    assert_eq!([0.0, 20.0, 47.0, 48.0].map(lanes_within), [0, 0, 1, 2]);
    let arrow = |lanes| {
        let shapes = shapes(|painter| paint_end(painter, ROW, &graph(), lanes, Color32::GRAY));
        shapes.iter().find_map(|shape| match shape {
            Shape::Path(path) => Some((path.visual_bounding_rect(), path.fill)),
            _ => None,
        })
    };
    assert_eq!(arrow(2), None);
    let (place, fill) = arrow(1).expect("there is an arrow");
    assert!(place.left() > ROW.left() + LANE_WIDTH);
    assert!(place.right() < ROW.left() + 2.0 * LANE_WIDTH);
    let commit = dot(&shapes(|painter| paint_dot(painter, ROW, &graph())));
    assert_eq!(fill, commit.1);
}
