use super::scale_of_desktop;
use crate::{
    scale::Scale,
    x11::xsettings::{Setting, XSettings},
};
use pretty_assertions::assert_eq;

fn settings<const COUNT: usize>(values: [(&str, i32); COUNT]) -> XSettings {
    let values = values.map(|(name, number)| (name.to_owned(), Setting::Integer(number)));
    XSettings {
        values: values.into_iter().collect(),
    }
}

fn scale(factor: f32) -> Scale {
    Scale::new(factor).unwrap()
}

#[test]
fn the_dpi_of_the_settings_wins_and_includes_the_scaling_factor() {
    let settings = settings([("Xft/DPI", 144 * 1024), ("Gdk/WindowScalingFactor", 2)]);
    assert_eq!(scale_of_desktop(&settings, Some("96")), scale(1.5));
}

#[test]
fn the_dpi_of_the_resources_is_next() {
    let settings = settings([("Gdk/WindowScalingFactor", 3)]);
    assert_eq!(scale_of_desktop(&settings, Some("192")), scale(2.0));
}

#[test]
fn the_scaling_factor_is_last() {
    let settings = settings([("Gdk/WindowScalingFactor", 3)]);
    assert_eq!(scale_of_desktop(&settings, None), scale(3.0));
    assert_eq!(scale_of_desktop(&settings, Some("none")), scale(3.0));
}

#[test]
fn a_desktop_that_says_nothing_useful_has_a_scale_of_one() {
    assert_eq!(scale_of_desktop(&settings([]), None), Scale::ONE);
    assert_eq!(
        scale_of_desktop(&settings([("Xft/DPI", -1)]), None),
        Scale::ONE,
    );
}
