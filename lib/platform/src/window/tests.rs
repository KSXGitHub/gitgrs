use super::{ResizeEdge, Window, WindowRequest, WindowState};
use egui::{FontDefinitions, pos2};
use pretty_assertions::assert_eq;

#[test]
fn requests_are_kept_in_order_and_taken_once() {
    let mut window = Window::new(WindowState::default());
    window.set_title("Repository");
    window.set_primary_selection("a1b2c3");
    window.set_fonts(FontDefinitions::empty());
    window.begin_resize(ResizeEdge::East);
    window.show_window_menu(pos2(1.0, 2.0));
    window.close();
    assert_eq!(
        window.take_requests(),
        [
            WindowRequest::SetTitle("Repository".to_owned()),
            WindowRequest::SetPrimarySelection("a1b2c3".to_owned()),
            WindowRequest::SetFonts(FontDefinitions::empty()),
            WindowRequest::BeginResize(ResizeEdge::East),
            WindowRequest::ShowWindowMenu(pos2(1.0, 2.0)),
            WindowRequest::Close,
        ],
    );
    assert_eq!(window.take_requests(), []);
}

/// <https://specifications.freedesktop.org/wm-spec/latest/ar01s04.html#id-1.5.4>
#[test]
fn edges_are_numbered_as_window_managers_number_them() {
    use ResizeEdge::{East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West};
    let clockwise = [
        NorthWest, North, NorthEast, East, SouthEast, South, SouthWest, West,
    ];
    assert_eq!(clockwise.map(|edge| edge as u32), [0, 1, 2, 3, 4, 5, 6, 7]);
}
