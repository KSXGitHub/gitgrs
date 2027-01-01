use super::{FontDescription, FontWeight};
use pretty_assertions::assert_eq;

fn parse(description: &str) -> (String, u16, Option<f32>) {
    let parsed = FontDescription::parse(description);
    (parsed.family, parsed.weight.0, parsed.size)
}

fn described(family: &str, weight: FontWeight, size: Option<f32>) -> (String, u16, Option<f32>) {
    (family.to_owned(), weight.0, size)
}

#[test]
fn a_family_and_a_size_are_told_apart() {
    let regular = FontWeight::REGULAR;
    assert_eq!(
        parse("Cantarell 11"),
        described("Cantarell", regular, Some(11.0)),
    );
    assert_eq!(
        parse("Ubuntu Sans 10.5"),
        described("Ubuntu Sans", regular, Some(10.5)),
    );
    assert_eq!(
        parse("Source Code Pro"),
        described("Source Code Pro", regular, None),
    );
}

#[test]
fn the_weight_is_read_and_other_styles_are_left_out() {
    assert_eq!(
        parse("Inter Bold 11"),
        described("Inter", FontWeight::BOLD, Some(11.0)),
    );
    assert_eq!(
        parse("Inter Semi-Bold Italic 9"),
        described("Inter", FontWeight(600), Some(9.0)),
    );
    assert_eq!(
        parse("Inter Light"),
        described("Inter", FontWeight(300), None),
    );
}

#[test]
fn a_style_within_the_name_belongs_to_the_family() {
    let expected = described("Black Han Sans", FontWeight::REGULAR, Some(12.0));
    assert_eq!(parse("Black Han Sans 12"), expected);
}

#[test]
fn the_first_family_of_a_list_is_taken() {
    let expected = described("Fira Code Light", FontWeight::BOLD, Some(11.0));
    assert_eq!(parse("Fira Code Light, monospace, Bold 11"), expected);
    assert_eq!(
        parse("Exo 2, 11"),
        described("Exo 2", FontWeight::REGULAR, Some(11.0)),
    );
}

#[test]
fn variations_are_left_out() {
    let expected = described("Adwaita Sans", FontWeight::REGULAR, Some(11.0));
    assert_eq!(parse("Adwaita Sans 11 @wght=350"), expected);
}

#[test]
fn an_empty_description_names_no_family() {
    assert_eq!(parse(""), described("", FontWeight::REGULAR, None));
    assert_eq!(parse("12"), described("", FontWeight::REGULAR, Some(12.0)));
}

#[test]
fn a_size_that_no_text_can_have_is_left_out() {
    for size in ["0", "-3", "inf", "NaN"] {
        let description = format!("Inter {size}");
        assert_eq!(
            parse(&description),
            described("Inter", FontWeight::REGULAR, None),
            "{size}",
        );
    }
}
