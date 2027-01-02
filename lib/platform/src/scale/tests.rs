use super::{InvalidScale, Scale};
use pretty_assertions::assert_eq;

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
