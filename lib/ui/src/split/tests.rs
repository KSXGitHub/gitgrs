use super::{Axis, Divider};
use egui::Id;
use pretty_assertions::assert_eq;

#[test]
fn an_area_gets_what_it_needs_as_long_as_there_is_room() {
    let divider = Divider {
        id: Id::unique("divider"),
        axis: Axis::Horizontal,
        least: [100.0, 300.0],
    };
    for (chosen, whole, expected) in [
        (200.0, 1000.0, 200.0),
        (50.0, 1000.0, 100.0),
        (900.0, 1000.0, 700.0),
        (400.0, 500.0, 250.0),
        (100.0, 150.0, 75.0),
    ] {
        assert_eq!(divider.fitting(chosen, whole), expected, "{chosen} {whole}");
    }
}
