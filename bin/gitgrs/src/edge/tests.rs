use super::react;
use egui::{
    Context, CursorIcon, Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, Sense, pos2,
};
use gitgrs_platform::{ResizeEdge, Window, WindowRequest, WindowState};
use pretty_assertions::assert_eq;

const WIDTH: f32 = 800.0;
const HEIGHT: f32 = 600.0;

/// Move the pointer somewhere in a window that is full of something to drag, and press the
/// button. Returns what the window is asked to do, and how the pointer looks.
fn press(position: Pos2, is_maximized: bool) -> (Vec<WindowRequest>, CursorIcon) {
    let button = Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    };
    point(position, is_maximized, vec![button])
}

/// Move the pointer somewhere, and let something happen there.
fn point(position: Pos2, is_maximized: bool, then: Vec<Event>) -> (Vec<WindowRequest>, CursorIcon) {
    let size = pos2(WIDTH, HEIGHT).to_vec2();
    let mut window = Window::new(WindowState {
        size,
        is_maximized,
        ..WindowState::default()
    });
    let context = Context::default();
    let mut cursor = CursorIcon::Default;
    for events in [
        vec![],
        vec![Event::PointerMoved(position)],
        vec![],
        then,
        vec![],
    ] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..RawInput::default()
        };
        let mut output = context.run_ui(input, |ui| {
            ui.interact(ui.max_rect(), Id::unique("content"), Sense::drag());
            react(ui, &mut window);
        });
        output.textures_delta.clear();
        cursor = output.platform_output.cursor_icon;
    }
    (window.take_requests(), cursor)
}

#[test]
fn each_edge_and_corner_can_be_pulled_at_once() {
    use ResizeEdge::*;
    let (right, bottom) = (WIDTH - 1.0, HEIGHT - 1.0);
    for (position, edge, cursor) in [
        (pos2(400.0, 1.0), North, CursorIcon::ResizeVertical),
        (pos2(400.0, bottom), South, CursorIcon::ResizeVertical),
        (pos2(1.0, 300.0), West, CursorIcon::ResizeHorizontal),
        (pos2(right, 300.0), East, CursorIcon::ResizeHorizontal),
        (pos2(1.0, 1.0), NorthWest, CursorIcon::ResizeNwSe),
        (pos2(right, 1.0), NorthEast, CursorIcon::ResizeNeSw),
        (pos2(1.0, bottom), SouthWest, CursorIcon::ResizeNeSw),
        (pos2(right, bottom), SouthEast, CursorIcon::ResizeNwSe),
        (pos2(10.0, 10.0), NorthWest, CursorIcon::ResizeNwSe),
        (pos2(400.0, 7.0), North, CursorIcon::ResizeVertical),
        (pos2(400.0, HEIGHT - 7.0), South, CursorIcon::ResizeVertical),
        (pos2(7.0, 300.0), West, CursorIcon::ResizeHorizontal),
        (pos2(WIDTH - 7.0, 300.0), East, CursorIcon::ResizeHorizontal),
    ] {
        let expected = (vec![WindowRequest::BeginResize(edge)], cursor);
        assert_eq!(press(position, false), expected, "{position}");
    }
}

#[test]
fn the_pointer_shows_an_edge_before_it_is_pulled() {
    let shown = (vec![], CursorIcon::ResizeVertical);
    assert_eq!(point(pos2(400.0, 1.0), false, vec![]), shown);
}

#[test]
fn there_is_nothing_to_pull_at_elsewhere() {
    let nothing = (vec![], CursorIcon::Default);
    assert_eq!(press(pos2(400.0, 10.0), false), nothing);
    assert_eq!(press(pos2(400.0, 1.0), true), nothing);
}
