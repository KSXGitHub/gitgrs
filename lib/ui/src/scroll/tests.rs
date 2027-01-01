use super::{Scroll, View};
use crate::theme::Theme;
use egui::{
    Context, Event, Id, Key, Modifiers, PointerButton, Popup, Pos2, RawInput, Rect, Sense, pos2,
    vec2,
};
use gitgrs_viewport::{Rows, Viewport};
use pretty_assertions::assert_eq;

const SCREEN: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(200.0, 100.0),
};
/// The thumb is a quarter of the track.
const CONTENT: u64 = 400;

/// The id of what has to have the focus for the keys to scroll.
fn keys() -> Id {
    Id::unique("keys")
}

/// Something to drag with a scroll bar over it.
struct List {
    context: Context,
    scroll: Scroll,
}

impl List {
    fn new() -> Self {
        let mut list = Self {
            context: Context::default(),
            scroll: Scroll::default(),
        };
        // What is under the pointer is known from the frame before.
        list.frame(Vec::new());
        list
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(SCREEN),
            events,
            ..RawInput::default()
        };
        let scroll = &mut self.scroll;
        let mut output = self.context.run_ui(input, |ui| {
            let id = Id::unique("list");
            let content = ui.interact(SCREEN, id, Sense::drag());
            scroll.react_to_keys(ui, SCREEN, keys());
            let view: View = scroll.view(ui, SCREEN, CONTENT);
            scroll.follow(ui, &content, &view);
            scroll.bar(ui, id, &view, CONTENT, &Theme::dark());
        });
        output.textures_delta.clear();
    }

    fn move_to(&mut self, position: Pos2) {
        self.frame(vec![Event::PointerMoved(position)]);
    }

    fn button(&mut self, position: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }

    /// Press the button somewhere, and return where the view is then.
    fn press(&mut self, position: Pos2) -> u64 {
        self.move_to(position);
        self.button(position, true);
        self.scroll.top()
    }
}

#[test]
fn parts_of_a_point_add_up() {
    let mut scroll = Scroll::default();
    for _ in 0..4 {
        scroll.move_by(2.75);
    }
    assert_eq!(scroll.top(), 11);
    scroll.move_by(-3.5);
    scroll.move_by(-3.5);
    assert_eq!(scroll.top(), 4);
    scroll.move_by(-100.0);
    assert_eq!(scroll.top(), 0);
}

#[test]
fn the_thumb_moves_with_the_pointer_that_holds_it() {
    let mut list = List::new();
    // The thumb is at the top, so that this takes it by its fifth point.
    assert_eq!(list.press(pos2(195.0, 5.0)), 0);
    list.move_to(pos2(195.0, 45.0));
    assert_eq!(list.scroll.top(), 160);
    list.move_to(pos2(195.0, 500.0));
    assert_eq!(list.scroll.top(), CONTENT - 100);
    list.button(pos2(195.0, 500.0), false);
    list.move_to(pos2(195.0, 5.0));
    assert_eq!(list.scroll.top(), CONTENT - 100);
}

#[test]
fn a_press_beside_the_thumb_brings_its_middle_there() {
    let mut list = List::new();
    let top = list.press(pos2(195.0, 60.0));
    let middle = top + 50;
    assert!((236..=244).contains(&middle), "{middle}");
}

#[test]
fn a_drag_beyond_an_edge_scrolls_on() {
    let mut list = List::new();
    assert_eq!(list.press(pos2(50.0, 50.0)), 0);
    list.move_to(pos2(50.0, 140.0));
    let down = list.scroll.top();
    assert!(down > 0);
    list.move_to(pos2(50.0, 140.0) + vec2(1.0, 0.0));
    let further = list.scroll.top();
    assert!(further > down);
    list.move_to(pos2(50.0, 50.0));
    let rest = list.scroll.top();
    list.move_to(pos2(51.0, 50.0));
    assert_eq!(list.scroll.top(), rest);
    list.move_to(pos2(50.0, -40.0));
    list.move_to(pos2(51.0, -40.0));
    assert!(list.scroll.top() < rest);
}

#[test]
fn the_keys_scroll_what_has_the_focus() {
    let mut list = List::new();
    let press = |list: &mut List, key| {
        list.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        list.scroll.top()
    };
    assert_eq!(press(&mut list, Key::ArrowDown), 0, "without the focus");
    list.context
        .memory_mut(|memory| memory.request_focus(keys()));
    // A page leaves one line of the last one in sight.
    for (key, expected) in [
        (Key::ArrowDown, 40),
        (Key::ArrowDown, 80),
        (Key::ArrowUp, 40),
        (Key::PageDown, 100),
        (Key::PageUp, 40),
        (Key::End, 300),
        (Key::Home, 0),
    ] {
        assert_eq!(press(&mut list, key), expected, "{key:?}");
    }
    assert!(list.context.memory(|memory| memory.has_focus(keys())));
    Popup::open_id(&list.context, Id::unique("menu"));
    assert_eq!(press(&mut list, Key::End), 0, "behind a menu");
}

const ROWS: Rows = Rows {
    count: 40,
    height: 10,
};

#[test]
fn a_row_is_brought_on_screen_by_the_shortest_way() {
    let mut list = List::new();
    for (row, expected) in [(5, 0), (15, 60), (10, 60), (2, 20)] {
        list.scroll.reveal_row(ROWS, row);
        list.frame(Vec::new());
        assert_eq!(list.scroll.top(), expected, "{row}");
    }
}

#[test]
fn a_view_knows_where_its_content_is_on_screen() {
    let view = View {
        rect: Rect::from_min_size(pos2(7.0, 30.0), vec2(200.0, 100.0)),
        port: Viewport {
            top: 50,
            height: 100,
        },
    };
    assert_eq!([50, 60, 45].map(|point| view.y(point)), [30.0, 40.0, 25.0]);
    let points = [30.0, 42.9, 10.0].map(|height| view.point_at(height));
    assert_eq!(points, [50, 62, 50]);
    let row = Rect::from_min_size(pos2(7.0, 50.0), vec2(200.0, 10.0));
    assert_eq!(view.row(ROWS, 7), row);
}
