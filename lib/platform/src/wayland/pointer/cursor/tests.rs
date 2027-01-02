use super::shape;
use crate::pointer_theme::names;
use egui::CursorIcon;
use pretty_assertions::assert_eq;

/// The protocol and the themes take their names from CSS.
#[test]
fn the_compositor_draws_the_shape_that_a_theme_would() {
    for icon in CursorIcon::ALL {
        let Some(shape) = shape(icon) else {
            assert_eq!(icon, CursorIcon::None);
            continue;
        };
        let name = names(icon).first().unwrap().replace('-', "");
        assert_eq!(format!("{shape:?}").to_lowercase(), name);
    }
}
