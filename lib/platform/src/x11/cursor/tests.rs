use super::names;
use egui::CursorIcon;

/// Every shape of the X cursor font that the table falls back to, and the names that
/// any theme has.
const LAST_RESORTS: [&str; 24] = [
    "X_cursor",
    "bottom_left_corner",
    "bottom_right_corner",
    "bottom_side",
    "cross",
    "crossed_circle",
    "fleur",
    "hand1",
    "hand2",
    "left_ptr",
    "left_side",
    "plus",
    "question_arrow",
    "right_side",
    "sb_h_double_arrow",
    "sb_v_double_arrow",
    "sizing",
    "target",
    "top_left_corner",
    "top_right_corner",
    "top_side",
    "watch",
    "xterm",
    "arrow",
];

#[test]
fn every_icon_ends_in_a_name_that_old_themes_have() {
    for icon in CursorIcon::ALL {
        let last = names(icon).last().unwrap();
        assert!(LAST_RESORTS.contains(last), "{icon:?} ends in {last}");
    }
}
