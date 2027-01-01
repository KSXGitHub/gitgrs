use super::{InvalidScale, Scale, scale_of_desktop};
use crate::xsettings::{Setting, XSettings};
use pretty_assertions::assert_eq;

fn settings<const COUNT: usize>(values: [(&str, i32); COUNT]) -> XSettings {
    let values = values.map(|(name, number)| (name.to_owned(), Setting::Integer(number)));
    XSettings {
        values: values.into_iter().collect(),
    }
}

#[test]
fn a_scale_is_read_from_text() {
    assert_eq!("1.5".parse(), Ok(Scale(1.5)));
    assert_eq!(" 2 ".parse(), Ok(Scale(2.0)));
    for text in ["", "big", "0", "-1", "NaN", "inf"] {
        assert_eq!(text.parse::<Scale>(), Err(InvalidScale), "{text:?}");
    }
}

#[test]
fn an_extreme_scale_is_brought_into_range() {
    assert_eq!(Scale::new(0.01), Some(Scale(0.5)));
    assert_eq!(Scale::new(1000.0), Some(Scale(8.0)));
}

#[test]
fn the_dpi_of_the_settings_wins_and_includes_the_scaling_factor() {
    let settings = settings([("Xft/DPI", 144 * 1024), ("Gdk/WindowScalingFactor", 2)]);
    assert_eq!(scale_of_desktop(&settings, Some("96")), Scale(1.5));
}

#[test]
fn the_dpi_of_the_resources_is_next() {
    let settings = settings([("Gdk/WindowScalingFactor", 3)]);
    assert_eq!(scale_of_desktop(&settings, Some("192")), Scale(2.0));
}

#[test]
fn the_scaling_factor_is_last() {
    let settings = settings([("Gdk/WindowScalingFactor", 3)]);
    assert_eq!(scale_of_desktop(&settings, None), Scale(3.0));
    assert_eq!(scale_of_desktop(&settings, Some("none")), Scale(3.0));
}

#[test]
fn a_desktop_that_says_nothing_useful_has_a_scale_of_one() {
    assert_eq!(scale_of_desktop(&settings([]), None), Scale::ONE);
    assert_eq!(
        scale_of_desktop(&settings([("Xft/DPI", -1)]), None),
        Scale::ONE,
    );
}
